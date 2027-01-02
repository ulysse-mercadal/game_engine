//! Changes that only move vertices.

use crate::common::selected;
use crate::merge::merge_with_others;
use crate::other_side::Symmetry;
use crate::symmetry::looking_outside;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use glam::{Affine3A, BVec3, Mat3, Vec3};
use mesh_tools_types::{
    Fade, Nearest, Selection, groups, smooth, smooth_in_place, thickness_directions,
};
use modeling_types::{Gesture, Operation, OperationError};
use std::collections::{BinaryHeap, HashMap};

/// Changes the vertices close to those that are selected too, less and less with the distance.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread {
    /// How far it goes. Nothing else moves when it is 0.
    pub radius: f32,
    /// Counts the distance along the edges, so that other parts of the mesh do not move.
    pub follows_edges: bool,
    /// How they follow less and less with the distance.
    pub fade: Fade,
}

impl Spread {
    /// For each vertex, how much it follows the selected ones, from 0 to 1. Hidden
    /// vertices do not follow.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `selected` - Whether each vertex is selected.
    fn weights(self, mesh: &EditMesh, selected: &[bool]) -> Vec<f32> {
        let distances = match self.follows_edges {
            true => distances_along_edges(mesh, selected, self.radius),
            false => distances(mesh, selected, self.radius),
        };
        let hidden = mesh.values::<bool>(Domain::Vertex, names::HIDDEN);
        let weights = distances.into_iter().enumerate().map(|(vertex, distance)| {
            if hidden.is_some_and(|hidden| hidden[vertex]) {
                return 0.0;
            }
            self.fade.at(distance, self.radius)
        });
        weights.collect()
    }

    /// The wheel changes the radius.
    ///
    /// # Arguments
    ///
    /// * `gesture` - What the user did.
    pub(crate) fn follow(self, gesture: &Gesture) -> Self {
        let radius = self.radius * 1.1_f32.powi(gesture.scrolled);
        Self { radius, ..self }
    }
}

/// How far each vertex is from the closest selected one, in a straight line.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selected` - Whether each vertex is selected.
/// * `longest` - How far to look. Farther vertices get an infinite distance.
fn distances(mesh: &EditMesh, selected: &[bool], longest: f32) -> Vec<f32> {
    let positions = mesh.positions().iter().zip(selected);
    let sources = positions.clone().filter(|(_, is_selected)| **is_selected);
    let sources = Nearest::new(sources.map(|(position, _)| *position).zip(0..).collect());
    let distances = positions.map(|(position, is_selected)| match is_selected {
        true => 0.0,
        false => sources.distance(*position, longest),
    });
    distances.collect()
}

/// How far each vertex is from the closest selected one, along the edges.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selected` - Whether each vertex is selected.
/// * `longest` - How far to look. The distance of farther vertices is not exact, and can be infinite.
fn distances_along_edges(mesh: &EditMesh, selected: &[bool], longest: f32) -> Vec<f32> {
    /// The closest one comes out of the heap first.
    #[derive(PartialEq)]
    struct Reached(f32, u32);
    impl Eq for Reached {}
    impl PartialOrd for Reached {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }
    impl Ord for Reached {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            other.0.total_cmp(&self.0).then(self.1.cmp(&other.1))
        }
    }
    let topology = Topology::new(mesh);
    let mut distances = vec![f32::INFINITY; selected.len()];
    let mut waiting = BinaryHeap::new();
    for (vertex, _) in (0..).zip(selected).filter(|(_, is_selected)| **is_selected) {
        distances[vertex as usize] = 0.0;
        waiting.push(Reached(0.0, vertex));
    }
    while let Some(Reached(distance, vertex)) = waiting.pop() {
        if distance > distances[vertex as usize] || distance > longest {
            continue;
        }
        for edge in topology.vertex_edges(vertex) {
            let [a, b] = mesh.edges()[*edge as usize];
            let other = if a == vertex { b } else { a };
            let distance = distance + mesh.position(a).distance(mesh.position(b));
            if distance < distances[other as usize] {
                distances[other as usize] = distance;
                waiting.push(Reached(distance, other));
            }
        }
    }
    distances
}

/// Moves the selected vertices, and those around them as much as they follow.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `followers` - How the vertices around and those of the other side follow.
/// * `merge_closer_than` - How close the selected vertices have to end to others to become one with
///   them. 0 never does.
/// * `place` - Where the vertices go, from where they are.
/// * `partly` - Gives where a vertex goes from its place, when it only follows by a part from 0 to 1.
///
/// # Errors
///
/// Fails if nothing is selected.
fn move_vertices(
    mesh: &EditMesh,
    followers: (Spread, Symmetry),
    merge_closer_than: f32,
    place: Affine3A,
    partly: impl Fn(Vec3, f32) -> Vec3,
) -> Result<EditMesh, OperationError> {
    let selection = selected(mesh)?;
    let (spread, symmetry) = followers;
    let (new, moved) = match spread.radius > 0.0 {
        true => moved_with_others(mesh, followers, |_, position, part| partly(position, part))?,
        false => {
            let mut new = mesh.clone();
            new.transform(place, |vertex| selection.vertices[vertex as usize]);
            let moved = symmetry.follow(mesh, &mut new, &selection.vertices);
            (new, moved)
        }
    };
    let new = match place.matrix3.determinant() < 0.0 {
        true => mirrored(&new, &moved, spread)?,
        false => new,
    };
    Ok(merged(new, &moved, merge_closer_than))
}

/// A mesh once its vertices went through a mirror, with faces that still look outside. Faces that only moved in part
/// stay as they are.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `moved` - Whether each vertex went through the mirror.
/// * `spread` - How the vertices around followed.
///
/// # Errors
///
/// Fails if the details of the mesh are not for it.
fn mirrored(mesh: &EditMesh, moved: &[bool], spread: Spread) -> Result<EditMesh, OperationError> {
    let is_moved = |vertex: u32| moved[vertex as usize];
    let faces: Vec<_> = mesh
        .faces()
        .map(|face| face.vertices().all(is_moved))
        .collect();
    let is_whole = spread.radius <= 0.0 && !moved.contains(&false);
    looking_outside(mesh, &faces, is_whole)
}

/// Merges vertices that moved with those that they are now close to.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `moved` - Whether each vertex moved.
/// * `closer_than` - How close they have to be. 0 never merges.
fn merged(mesh: EditMesh, moved: &[bool], closer_than: f32) -> EditMesh {
    if closer_than <= 0.0 {
        return mesh;
    }
    let moved = Selection::of_vertices(&mesh, |vertex| moved[vertex as usize]);
    merge_with_others(mesh, &moved, closer_than)
}

/// The same as [`move_vertices`], for each piece of the selection from its own middle.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `followers` - How the vertices around and those of the other side follow.
/// * `merge_closer_than` - How close the selected vertices have to end to others to become one with
///   them. 0 never does.
/// * `place` - Where the vertices around a point go, from where they are.
/// * `partly` - Gives where a vertex around a point goes from its place, when it only follows by a part from 0
///   to 1.
///
/// # Errors
///
/// Fails if nothing is selected.
fn move_pieces(
    mesh: &EditMesh,
    followers: (Spread, Symmetry),
    merge_closer_than: f32,
    place: impl Fn(Vec3) -> Affine3A,
    partly: impl Fn(Vec3, Vec3, f32) -> Vec3,
) -> Result<EditMesh, OperationError> {
    let selection = selected(mesh)?;
    let (spread, symmetry) = followers;
    let pieces = Pieces::of(mesh, &selection);
    let has_normals = mesh.values::<Vec3>(Domain::Corner, names::NORMAL).is_some();
    let (new, moved) = match has_normals && spread.radius <= 0.0 {
        true => {
            let mut new = mesh.clone();
            for (piece, center) in (0..).zip(&pieces.centers) {
                new.transform(place(*center), |vertex| {
                    pieces.of_vertices[vertex as usize] == Some(piece)
                });
            }
            let moved = symmetry.follow(mesh, &mut new, &selection.vertices);
            (new, moved)
        }
        false => {
            let selected = (0..).zip(mesh.positions()).zip(&selection.vertices);
            let selected = selected.filter(|(_, is_selected)| **is_selected);
            let selected = selected.map(|((vertex, position), _)| (*position, vertex));
            let selected = Nearest::new(selected.collect());
            moved_with_others(mesh, followers, |vertex, position, part| {
                let own = pieces.of_vertices[vertex as usize];
                let closest = || {
                    let closest = selected.find(position, f32::INFINITY)?;
                    pieces.of_vertices[closest as usize]
                };
                match own.or_else(closest) {
                    Some(piece) => partly(pieces.centers[piece as usize], position, part),
                    None => position,
                }
            })?
        }
    };
    let new = match place(Vec3::ZERO).matrix3.determinant() < 0.0 {
        true => mirrored(&new, &moved, spread)?,
        false => new,
    };
    Ok(merged(new, &moved, merge_closer_than))
}

/// The pieces of a selection that do not touch each other.
struct Pieces {
    /// For each vertex, the number of its piece. `None` if it is not selected.
    of_vertices: Vec<Option<u32>>,
    /// The middle of the vertices of each piece.
    centers: Vec<Vec3>,
}

impl Pieces {
    /// Those of a selection.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `selection` - What is selected in it.
    fn of(mesh: &EditMesh, selection: &Selection) -> Self {
        let edges = selection.elements(Domain::Edge);
        let edges = edges.map(|edge| mesh.edges()[edge as usize]);
        let groups = groups(mesh.count(Domain::Vertex), edges);
        let mut numbers = HashMap::new();
        let mut sums: Vec<(Vec3, f32)> = Vec::new();
        let mut of_vertices = vec![None; groups.len()];
        for vertex in selection.elements(Domain::Vertex) {
            let number = *numbers.entry(groups[vertex as usize]).or_insert_with(|| {
                sums.push((Vec3::ZERO, 0.0));
                sums.len() as u32 - 1
            });
            let (sum, count) = &mut sums[number as usize];
            *sum += mesh.position(vertex);
            *count += 1.0;
            of_vertices[vertex as usize] = Some(number);
        }
        let centers = sums.into_iter().map(|(sum, count)| sum / count);
        Self {
            of_vertices,
            centers: centers.collect(),
        }
    }
}

/// Gives where a vertex goes from its place when it follows by a part, in a straight line.
///
/// # Arguments
///
/// * `place` - Where it goes when it follows entirely.
fn straight(place: Affine3A) -> impl Fn(Vec3, f32) -> Vec3 {
    move |position, part| position.lerp(place.transform_point3(position), part)
}

/// Gives another place to the selected vertices, and moves those around them as much as they follow.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `spread` - How the vertices around follow.
/// * `symmetry` - How those of the other side follow.
/// * `place` - Gives the new place of a vertex, from its number and the old one.
///
/// # Errors
///
/// Fails if nothing is selected, or if a new place is not a number.
pub(crate) fn moved(
    mesh: &EditMesh,
    (spread, symmetry): (Spread, Symmetry),
    place: impl Fn(u32, Vec3) -> Vec3,
) -> Result<EditMesh, OperationError> {
    let place = |vertex, position: Vec3, part| position.lerp(place(vertex, position), part);
    Ok(moved_with_others(mesh, (spread, symmetry), place)?.0)
}

/// Does the same as [`moved`]. Also gives the selected vertices with those of the other side that follow them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `spread` - How the vertices around follow.
/// * `symmetry` - How those of the other side follow.
/// * `place` - Gives the new place of a vertex, from its number, the old one and how much it follows, from 0 to 1.
///
/// # Errors
///
/// Fails if nothing is selected, or if a new place is not a number.
fn moved_with_others(
    mesh: &EditMesh,
    (spread, symmetry): (Spread, Symmetry),
    place: impl Fn(u32, Vec3, f32) -> Vec3,
) -> Result<(EditMesh, Vec<bool>), OperationError> {
    let selection = selected(mesh)?;
    let weights: Vec<_> = match spread.radius > 0.0 {
        true => spread.weights(mesh, &selection.vertices),
        false => selection.vertices.iter().map(|it| f32::from(*it)).collect(),
    };
    let mut new = mesh.clone();
    let positions = (0..).zip(new.positions_mut()).zip(weights);
    for ((vertex, position), weight) in positions.filter(|(_, weight)| *weight > 0.0) {
        *position = place(vertex, *position, weight);
        if !position.is_finite() {
            return Err(OperationError::new("a setting is not a number"));
        }
    }
    let follow = symmetry.follow(mesh, &mut new, &selection.vertices);
    Ok((new, follow))
}

/// Turns or stretches the places around a point.
///
/// # Arguments
///
/// * `center` - The point, which does not move.
/// * `turn` - What turns or stretches.
fn around(center: Vec3, turn: Mat3) -> Affine3A {
    Affine3A::from_mat3_translation(turn, center - turn * center)
}

/// Moves what is selected.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.move")]
pub struct Move {
    /// How far along each axis of the mesh, in meters.
    pub offset: Vec3,
    /// What else moves around the selection.
    pub spread: Spread,
    /// Changes the other side of the mesh too.
    pub symmetry: Symmetry,
    /// Selected vertices that end closer than this to another one become one with it, in meters.
    /// 0 never merges.
    pub merge_closer_than: f32,
}

impl Operation for Move {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            offset: gesture.offset(None),
            spread: self.spread.follow(gesture),
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let place = Affine3A::from_translation(self.offset);
        move_vertices(
            mesh,
            (self.spread, self.symmetry),
            self.merge_closer_than,
            place,
            straight(place),
        )
    }
}

/// How to turn what is in an object. A mirror makes it turn the other way.
///
/// # Arguments
///
/// * `axis` - What to turn around, in the mesh and of length 1.
/// * `angle` - In radians.
/// * `stretch` - How the object stretches the mesh.
pub(crate) fn turn(axis: Vec3, angle: f32, stretch: Option<Mat3>) -> Mat3 {
    let even = Mat3::from_axis_angle(axis, angle);
    let Some(stretch) = stretch else {
        return even;
    };
    let seen = (stretch * axis).normalize_or(axis);
    let seen = Mat3::from_axis_angle(seen, angle * stretch.determinant().signum());
    let turn = stretch.inverse() * seen * stretch;
    if turn.is_finite() { turn } else { even }
}

/// Turns what is selected around a point.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.rotate")]
pub struct Rotate {
    /// In radians.
    pub angle: f32,
    /// What to turn around.
    pub axis: Vec3,
    /// The point that does not move, in the mesh.
    pub center: Vec3,
    /// Turns each piece of the selection around its own middle, instead of the center.
    pub is_each_alone: bool,
    /// How the object stretches the mesh, for what turns to keep its shape in the world. Each line
    /// is where an axis of the mesh goes.
    pub stretch: Option<Mat3>,
    /// What else moves around the selection.
    pub spread: Spread,
    /// Changes the other side of the mesh too.
    pub symmetry: Symmetry,
    /// Selected vertices that end closer than this to another one become one with it, in meters.
    /// 0 never merges.
    pub merge_closer_than: f32,
}

impl Default for Rotate {
    fn default() -> Self {
        Self {
            angle: 0.0,
            axis: Vec3::Y,
            center: Vec3::ZERO,
            is_each_alone: false,
            stretch: None,
            spread: Spread::default(),
            symmetry: Symmetry::default(),
            merge_closer_than: 0.0,
        }
    }
}

impl Operation for Rotate {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        let (axis, angle) = gesture.turn();
        Self {
            angle,
            axis,
            center: gesture.center,
            stretch: gesture.stretch(),
            spread: self.spread.follow(gesture),
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let axis = self.axis.normalize_or(Vec3::Y);
        let place =
            |center: Vec3, part: f32| around(center, turn(axis, self.angle * part, self.stretch));
        let followers = (self.spread, self.symmetry);
        if self.is_each_alone {
            return move_pieces(
                mesh,
                followers,
                self.merge_closer_than,
                |center| place(center, 1.0),
                |center, position, part| place(center, part).transform_point3(position),
            );
        }
        move_vertices(
            mesh,
            followers,
            self.merge_closer_than,
            place(self.center, 1.0),
            |position, part| place(self.center, part).transform_point3(position),
        )
    }
}

/// Makes what is selected larger or smaller, from a point.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.resize")]
pub struct Resize {
    /// How much it grows along each axis: each line is where one of them goes.
    pub factors: Mat3,
    /// The point that does not move, in the mesh.
    pub center: Vec3,
    /// Resizes each piece of the selection from its own middle, instead of the center.
    pub is_each_alone: bool,
    /// What else moves around the selection.
    pub spread: Spread,
    /// Changes the other side of the mesh too.
    pub symmetry: Symmetry,
    /// Selected vertices that end closer than this to another one become one with it, in meters.
    /// 0 never merges.
    pub merge_closer_than: f32,
}

impl Default for Resize {
    fn default() -> Self {
        Self {
            factors: Mat3::IDENTITY,
            center: Vec3::ZERO,
            is_each_alone: false,
            spread: Spread::default(),
            symmetry: Symmetry::default(),
            merge_closer_than: 0.0,
        }
    }
}

impl Operation for Resize {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            factors: gesture.factors(),
            center: gesture.center,
            spread: self.spread.follow(gesture),
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let followers = (self.spread, self.symmetry);
        if self.is_each_alone {
            let place = |center: Vec3| around(center, self.factors);
            return move_pieces(
                mesh,
                followers,
                self.merge_closer_than,
                place,
                |center, position, part| straight(place(center))(position, part),
            );
        }
        let place = around(self.center, self.factors);
        move_vertices(
            mesh,
            followers,
            self.merge_closer_than,
            place,
            straight(place),
        )
    }
}

/// Moves each vertex along the direction that the surface looks to.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.push_along_normals")]
pub struct PushAlongNormals {
    /// How far they go, in meters. Below 0, they go inside.
    pub distance: f32,
    /// Moves the faces by this distance, so corners go farther. Otherwise, it is the vertices.
    pub is_even: bool,
    /// Changes the other side of the mesh too.
    pub symmetry: Symmetry,
}

impl Default for PushAlongNormals {
    fn default() -> Self {
        Self {
            distance: 0.0,
            is_even: true,
            symmetry: Symmetry::default(),
        }
    }
}

impl Operation for PushAlongNormals {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            distance: gesture.typed.unwrap_or(gesture.away),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let directions = thickness_directions(mesh, &Topology::new(mesh), |_| true);
        let mut new = mesh.clone();
        let positions = new.positions_mut();
        for vertex in selection.elements(Domain::Vertex) {
            let direction = directions[vertex as usize];
            let direction = match self.is_even {
                true => direction,
                false => direction.normalize_or_zero(),
            };
            positions[vertex as usize] += direction * self.distance;
        }
        self.symmetry.follow(mesh, &mut new, &selection.vertices);
        Ok(new)
    }
}

/// Moves each vertex towards the middle of its neighbors.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.smooth")]
pub struct SmoothVertices {
    /// How far they go: 0 does nothing, 1 goes all the way.
    pub factor: f32,
    /// How many times it is done.
    pub repeat: u32,
    /// Moves the vertices along X.
    pub x: bool,
    /// Moves them along Y.
    pub y: bool,
    /// Moves them along Z.
    pub z: bool,
}

impl Default for SmoothVertices {
    fn default() -> Self {
        Self {
            factor: 0.5,
            repeat: 1,
            x: true,
            y: true,
            z: true,
        }
    }
}

impl Operation for SmoothVertices {
    /// They go further as the mouse leaves the middle, and the wheel does it again.
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        let (factor, repeat) = smoother(self.factor, self.repeat, gesture);
        Self {
            factor,
            repeat,
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let amount = |vertex| f32::from(selection.vertices[vertex as usize]) * self.factor;
        let mut smoothed = mesh.clone();
        smooth(&mut smoothed, amount, self.repeat.min(1000));
        Ok(only_along(mesh, smoothed, [self.x, self.y, self.z]))
    }
}

/// The mesh whose vertices only moved along some axes.
///
/// # Arguments
///
/// * `before` - The mesh before they moved.
/// * `after` - The same mesh once they did.
/// * `axes` - Whether they can move along X, Y and Z.
fn only_along(before: &EditMesh, mut after: EditMesh, axes: [bool; 3]) -> EditMesh {
    if axes != [true; 3] {
        let axes = BVec3::from_array(axes);
        let places = after.positions_mut().iter_mut().zip(before.positions());
        places.for_each(|(place, old)| *place = Vec3::select(axes, *place, *old));
    }
    after
}

/// How much a gesture smooths, and how many times.
///
/// # Arguments
///
/// * `factor` - How much before the gesture.
/// * `repeat` - How many times before it.
/// * `gesture` - The gesture.
fn smoother(factor: f32, repeat: u32, gesture: &Gesture) -> (f32, u32) {
    let factor = gesture.typed.unwrap_or(factor * gesture.scale);
    let repeat = repeat.saturating_add_signed(gesture.scrolled).max(1);
    (factor.clamp(0.0, 1.0), repeat)
}

/// Moves each vertex towards the middle of its neighbors, without making the shape smaller.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.smooth_in_place")]
pub struct SmoothInPlace {
    /// How far they go, from 0 to 1.
    pub factor: f32,
    /// How many times it is done.
    pub repeat: u32,
    /// Moves the vertices along X.
    pub x: bool,
    /// Moves them along Y.
    pub y: bool,
    /// Moves them along Z.
    pub z: bool,
}

impl Default for SmoothInPlace {
    fn default() -> Self {
        Self {
            factor: 1.0,
            repeat: 5,
            x: true,
            y: true,
            z: true,
        }
    }
}

impl Operation for SmoothInPlace {
    /// See [`SmoothVertices`].
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        let (factor, repeat) = smoother(self.factor, self.repeat, gesture);
        Self {
            factor,
            repeat,
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let factor = self.factor.clamp(0.0, 1.0);
        let amount = |vertex| f32::from(selection.vertices[vertex as usize]) * factor;
        let mut smoothed = mesh.clone();
        smooth_in_place(&mut smoothed, amount, self.repeat.min(1000));
        Ok(only_along(mesh, smoothed, [self.x, self.y, self.z]))
    }
}
