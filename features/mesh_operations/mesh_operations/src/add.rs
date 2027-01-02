//! Simple shapes to start from. Each one is added to the mesh, in its center, and selected.

mod icosphere;
mod knot;

pub use icosphere::AddIcosphere;
pub use knot::AddKnot;

use crate::common::with_selection;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, names};
use engine_api::ecs::Component;
use glam::{Affine3A, EulerRot, Mat3, Quat, Vec2, Vec3};
use mesh_tools_types::Selection;
use modeling_types::{Operation, OperationError};
use std::f32::consts::{PI, TAU};

/// Where a new shape goes, from its size and the center of the mesh.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Where its middle is.
    pub center: Vec3,
    /// How it is turned, in degrees: around X, then Y, then Z.
    pub turn: Vec3,
    /// How many times larger it is along each of its own axes.
    pub scale: Vec3,
    /// How the object stretches the mesh, for the shape to be turned and sized as in the world. Each
    /// line is where an axis of the mesh goes.
    pub stretch: Option<Mat3>,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            center: Vec3::ZERO,
            turn: Vec3::ZERO,
            scale: Vec3::ONE,
            stretch: None,
        }
    }
}

impl Placement {
    /// From the shape to the mesh.
    fn transform(self) -> Affine3A {
        let [x, y, z] = self.turn.to_array().map(f32::to_radians);
        let turn = Quat::from_euler(EulerRot::ZYX, z, y, x);
        let to_mesh = self.stretch.unwrap_or(Mat3::IDENTITY).inverse();
        let axes = to_mesh * Mat3::from_quat(turn) * Mat3::from_diagonal(self.scale);
        Affine3A::from_mat3_translation(axes, self.center)
    }
}

/// Faces with the texture coordinates of each of their corners.
#[derive(Default)]
struct Shape {
    positions: Vec<Vec3>,
    faces: Vec<Vec<u32>>,
    uv: Vec<Vec2>,
    /// Edges without a face.
    edges: Vec<[u32; 2]>,
}

impl Shape {
    /// Adds a vertex and returns its number.
    ///
    /// # Arguments
    ///
    /// * `position` - Where it is.
    fn vertex(&mut self, position: Vec3) -> u32 {
        self.positions.push(position);
        self.positions.len() as u32 - 1
    }

    /// Adds a face.
    ///
    /// # Arguments
    ///
    /// * `corners` - The vertices around it, each with its texture coordinates.
    fn face(&mut self, corners: impl IntoIterator<Item = (u32, Vec2)>) {
        let (vertices, uv): (Vec<_>, Vec<_>) = corners.into_iter().unzip();
        self.faces.push(vertices);
        self.uv.extend(uv);
    }

    /// Puts the shape somewhere else. Its faces still look outside when an axis goes the other way.
    ///
    /// # Arguments
    ///
    /// * `at` - Where it goes.
    fn placed(mut self, at: Placement) -> Self {
        let place = at.transform();
        for position in &mut self.positions {
            *position = place.transform_point3(*position);
        }
        if place.matrix3.determinant() < 0.0 {
            self.turn_over();
        }
        self
    }

    /// Makes the faces look to the other side.
    fn turn_over(&mut self) {
        let mut start = 0;
        for face in &mut self.faces {
            self.uv[start..start + face.len()].reverse();
            start += face.len();
            face.reverse();
        }
    }

    /// Adds the shape to a mesh, and selects it.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `at` - Where it goes in the mesh.
    fn add_to(self, mesh: &EditMesh, at: Placement) -> Result<EditMesh, OperationError> {
        let shape = self.placed(at);
        if !shape.positions.iter().all(|place| place.is_finite()) {
            return Err(OperationError::new("the size is not a number"));
        }
        let mut builder = MeshBuilder::new(mesh);
        builder.copy_all(|position| position);
        let first = builder.vertex_count() as u32;
        for position in shape.positions {
            builder.vertex(position, Mix::nothing());
        }
        for face in shape.faces {
            let corners = face
                .into_iter()
                .map(|vertex| (first + vertex, Mix::nothing()));
            builder.face(corners, Mix::nothing());
        }
        for edge in shape.edges {
            builder.edge(edge.map(|vertex| first + vertex), Mix::nothing());
        }
        let mut new = builder.finish();
        let corners = mesh.count(Domain::Corner);
        if new.count(Domain::Corner) > corners {
            let name = mesh.drawn_uv().unwrap_or(names::UV).to_owned();
            new.values_mut(Domain::Corner, &name)[corners..].copy_from_slice(&shape.uv);
        }
        let selection = Selection::of_vertices(&new, |vertex| vertex >= first);
        Ok(with_selection(new, &selection))
    }
}

/// Adds a flat square, that looks up.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_plane")]
pub struct AddPlane {
    /// The length of its sides, in meters.
    pub size: f32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddPlane {
    fn default() -> Self {
        Self {
            size: 1.0,
            at: Placement::default(),
        }
    }
}

impl Operation for AddPlane {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        grid(self.size, 1, 1).add_to(mesh, self.at)
    }
}

/// A plane made of many squares.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_grid")]
pub struct AddGrid {
    /// The length of its sides, in meters.
    pub size: f32,
    /// How many squares there are along X.
    pub columns: u32,
    /// How many squares there are along Z.
    pub rows: u32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddGrid {
    fn default() -> Self {
        Self {
            size: 1.0,
            columns: 10,
            rows: 10,
            at: Placement::default(),
        }
    }
}

impl Operation for AddGrid {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let [columns, rows] = [self.columns, self.rows].map(|count| count.clamp(1, 1000));
        grid(self.size, columns, rows).add_to(mesh, self.at)
    }
}

/// A flat square cut in smaller faces, that look up.
///
/// # Arguments
///
/// * `size` - The length of each side.
/// * `columns` - How many faces along X, at least one.
/// * `rows` - How many faces along Z, at least one.
fn grid(size: f32, columns: u32, rows: u32) -> Shape {
    let mut shape = Shape::default();
    let place =
        |column: u32, row: u32| Vec2::new(column as f32 / columns as f32, row as f32 / rows as f32);
    for row in 0..=rows {
        for column in 0..=columns {
            let place = (place(column, row) - 0.5) * size;
            shape.vertex(Vec3::new(place.x, 0.0, place.y));
        }
    }
    for row in 0..rows {
        for column in 0..columns {
            let corners = [(0, 0), (0, 1), (1, 1), (1, 0)];
            shape.face(corners.map(|(right, down)| {
                let (column, row) = (column + right, row + down);
                (row * (columns + 1) + column, place(column, row))
            }));
        }
    }
    shape
}

/// Adds a cube, with its middle at the center of the mesh.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_cube")]
pub struct AddCube {
    /// The length of its sides, in meters.
    pub size: f32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddCube {
    fn default() -> Self {
        Self {
            size: 1.0,
            at: Placement::default(),
        }
    }
}

impl Operation for AddCube {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        cube(1, |place| place * self.size / 2.0).add_to(mesh, self.at)
    }
}

/// A ball made of squares, without poles.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_round_cube")]
pub struct AddRoundCube {
    /// From the center to the surface, in meters.
    pub radius: f32,
    /// Squares along each side of the cube that it is made from.
    pub segments: u32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddRoundCube {
    fn default() -> Self {
        Self {
            radius: 0.5,
            segments: 8,
            at: Placement::default(),
        }
    }
}

impl Operation for AddRoundCube {
    /// Each step on a side of the cube is the same angle, so that squares are almost
    /// the same everywhere.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let round = |place: Vec3| (place * PI / 4.0).map(f32::tan).normalize_or_zero();
        let shape = cube(self.segments.clamp(1, 200), |place| {
            round(place) * self.radius
        });
        shape.add_to(mesh, self.at)
    }
}

/// A cube from -1 to 1. Its texture is a cross. Each side has its right and up
/// directions, as they are seen from outside, and its place in the cross. Whole numbers
/// tell which vertices two sides share.
///
/// # Arguments
///
/// * `segments` - How many faces along each edge.
/// * `place` - Where each point of the cube really goes.
fn cube(segments: u32, place: impl Fn(Vec3) -> Vec3) -> Shape {
    let sides = [
        (Vec3::X, Vec3::Y, [1.0, 1.0]),
        (Vec3::NEG_X, Vec3::Y, [3.0, 1.0]),
        (Vec3::NEG_Z, Vec3::Y, [2.0, 1.0]),
        (Vec3::Z, Vec3::Y, [0.0, 1.0]),
        (Vec3::X, Vec3::NEG_Z, [1.0, 0.0]),
        (Vec3::X, Vec3::Z, [1.0, 2.0]),
    ];
    let mut shape = Shape::default();
    let mut known = std::collections::HashMap::new();
    let count = segments as i32;
    for (right, up, tile) in sides {
        let out = right.cross(up);
        let corner = |column: i32, row: i32| {
            let on_cube = out * count as f32
                + right * (column * 2 - count) as f32
                + up * (row * 2 - count) as f32;
            let part = Vec2::new(column as f32, (count - row) as f32) / count as f32;
            (
                on_cube,
                (Vec2::from_array(tile) + part) / Vec2::new(4.0, 3.0),
            )
        };
        for row in 0..count {
            for column in 0..count {
                let steps = [(0, 0), (1, 0), (1, 1), (0, 1)];
                let corners = steps.map(|(right, up)| {
                    let (on_cube, uv) = corner(column + right, row + up);
                    let key = on_cube.as_ivec3();
                    let vertex = *known
                        .entry(key)
                        .or_insert_with(|| shape.vertex(place(on_cube / count as f32)));
                    (vertex, uv)
                });
                shape.face(corners);
            }
        }
    }
    shape
}

/// Adds a flat circle: a line, or a face with many sides.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_circle")]
pub struct AddCircle {
    /// From the center to the line, in meters.
    pub radius: f32,
    /// How many vertices the line has.
    pub vertices: u32,
    /// Whether there is a face inside of the line.
    pub is_filled: bool,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddCircle {
    fn default() -> Self {
        Self {
            radius: 0.5,
            vertices: 32,
            is_filled: false,
            at: Placement::default(),
        }
    }
}

const MAX_SIDES: u32 = 1000;

/// A point on a circle, from above. It turns so that faces look up.
///
/// # Arguments
///
/// * `step` - The number of the point.
/// * `count` - How many points there are on the circle.
fn on_circle(step: u32, count: u32) -> Vec3 {
    let (sine, cosine) = (step as f32 / count as f32 * TAU).sin_cos();
    Vec3::new(cosine, 0.0, -sine)
}

/// The texture coordinates of a point of a flat shape, seen from above.
///
/// # Arguments
///
/// * `place` - The point, from -1 to 1.
fn flat_uv(place: Vec3) -> Vec2 {
    Vec2::new(place.x, place.z) / 2.0 + 0.5
}

impl Operation for AddCircle {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let count = self.vertices.clamp(3, MAX_SIDES);
        let mut shape = Shape::default();
        let points: Vec<_> = (0..count).map(|step| on_circle(step, count)).collect();
        points
            .iter()
            .for_each(|point| _ = shape.vertex(*point * self.radius));
        match self.is_filled {
            true => shape.face((0..).zip(points.iter().map(|point| flat_uv(*point)))),
            false => shape.edges = (0..count).map(|step| [step, (step + 1) % count]).collect(),
        }
        shape.add_to(mesh, self.at)
    }
}

/// Adds a vertical cylinder, closed at both ends.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_cylinder")]
pub struct AddCylinder {
    /// From the axis to the side, in meters.
    pub radius: f32,
    /// From one end to the other, in meters.
    pub height: f32,
    /// How many vertices each end has.
    pub vertices: u32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddCylinder {
    fn default() -> Self {
        Self {
            radius: 0.5,
            height: 1.0,
            vertices: 32,
            at: Placement::default(),
        }
    }
}

impl Operation for AddCylinder {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        tube(self.radius, self.radius, self.height, self.vertices).add_to(mesh, self.at)
    }
}

/// Adds a vertical cone. It is cut at the top when the second radius is not 0.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_cone")]
pub struct AddCone {
    /// The one of the bottom, in meters.
    pub radius: f32,
    /// The one of the top, in meters. 0 for a point.
    pub top_radius: f32,
    /// From the bottom to the top, in meters.
    pub height: f32,
    /// How many vertices the bottom has.
    pub vertices: u32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddCone {
    fn default() -> Self {
        Self {
            radius: 0.5,
            top_radius: 0.0,
            height: 1.0,
            vertices: 32,
            at: Placement::default(),
        }
    }
}

impl Operation for AddCone {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        tube(self.radius, self.top_radius, self.height, self.vertices).add_to(mesh, self.at)
    }
}

/// A shape around the axis Y, closed at both ends. An end without a radius is a tip.
/// The sides are in the lower half of the texture, and both ends in the upper one.
///
/// # Arguments
///
/// * `bottom` - The radius of the lower end.
/// * `top` - The radius of the upper end.
/// * `height` - How far both ends are from each other. Below 0, the one at the bottom comes above the other.
/// * `vertices` - How many vertices go around it.
fn tube(bottom: f32, top: f32, height: f32, vertices: u32) -> Shape {
    let count = vertices.clamp(3, MAX_SIDES);
    let mut shape = Shape::default();
    let points: Vec<_> = (0..count).map(|step| on_circle(step, count)).collect();
    let mut ring = |radius: f32, height: f32| -> Vec<u32> {
        if radius <= 0.0 {
            let tip = shape.vertex(Vec3::Y * height);
            return vec![tip; count as usize];
        }
        let points = points.iter();
        points
            .map(|point| shape.vertex(*point * radius + Vec3::Y * height))
            .collect()
    };
    let low = ring(bottom, -height / 2.0);
    let high = ring(top, height / 2.0);
    let on_side = |step: usize, high: f32| Vec2::new(step as f32 / count as f32, 1.0 - high / 2.0);
    for step in 0..count as usize {
        let next = (step + 1) % count as usize;
        let mut corners = vec![
            (low[step], on_side(step, 0.0)),
            (low[next], on_side(step + 1, 0.0)),
            (high[next], on_side(step + 1, 1.0)),
            (high[step], on_side(step, 1.0)),
        ];
        corners.dedup_by_key(|(vertex, _)| *vertex);
        if corners.len() > 1 && corners[0].0 == corners[corners.len() - 1].0 {
            corners.pop();
        }
        if corners.len() > 2 {
            shape.face(corners);
        }
    }
    let end = |place: Vec3, left: f32| flat_uv(place) / 2.0 + Vec2::X * left;
    if top > 0.0 {
        shape.face(
            high.iter()
                .copied()
                .zip(points.iter().map(|it| end(*it, 0.0))),
        );
    }
    if bottom > 0.0 {
        let points = points
            .iter()
            .map(|it| end(Vec3::new(it.x, 0.0, -it.z), 0.5));
        shape.face(low.iter().copied().zip(points).rev());
    }
    if height < 0.0 {
        shape.turn_over();
    }
    shape
}

/// A ball with two poles.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_sphere")]
pub struct AddSphere {
    /// From the center to the surface, in meters.
    pub radius: f32,
    /// Around the vertical axis.
    pub segments: u32,
    /// From one pole to the other.
    pub rings: u32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddSphere {
    fn default() -> Self {
        Self {
            radius: 0.5,
            segments: 32,
            rings: 16,
            at: Placement::default(),
        }
    }
}

impl Operation for AddSphere {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let (segments, rings) = (
            self.segments.clamp(3, MAX_SIDES),
            self.rings.clamp(2, MAX_SIDES),
        );
        let mut shape = Shape::default();
        let lines = (0..=rings).map(|ring| {
            let (radius, height) = (ring as f32 / rings as f32 * PI).sin_cos();
            if ring == 0 || ring == rings {
                let pole = shape.vertex(Vec3::Y * height * self.radius);
                return vec![pole; segments as usize];
            }
            let points = (0..segments).map(|step| {
                let place = on_circle(step, segments) * radius + Vec3::Y * height;
                shape.vertex(place * self.radius)
            });
            points.collect()
        });
        let lines: Vec<Vec<u32>> = lines.collect();
        let uv = |step: u32, ring: u32| {
            Vec2::new(step as f32 / segments as f32, ring as f32 / rings as f32)
        };
        for ring in 0..rings {
            let [high, low] = [ring, ring + 1].map(|ring| &lines[ring as usize]);
            for step in 0..segments {
                let next = ((step + 1) % segments) as usize;
                let place = step as usize;
                let mut corners = vec![(low[place], uv(step, ring + 1))];
                if ring + 1 < rings {
                    corners.push((low[next], uv(step + 1, ring + 1)));
                }
                corners.push((high[next], uv(step + 1, ring)));
                if ring > 0 {
                    corners.push((high[place], uv(step, ring)));
                }
                shape.face(corners);
            }
        }
        shape.add_to(mesh, self.at)
    }
}

/// A ring, like a tire.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_torus")]
pub struct AddTorus {
    /// From the center to the middle of the ring.
    pub radius: f32,
    /// Of the ring itself.
    pub thickness: f32,
    /// How many parts there are around the hole.
    pub segments: u32,
    /// Around the thickness.
    pub sides: u32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddTorus {
    fn default() -> Self {
        Self {
            radius: 0.5,
            thickness: 0.125,
            segments: 48,
            sides: 12,
            at: Placement::default(),
        }
    }
}

impl Operation for AddTorus {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let [segments, sides] = [self.segments, self.sides].map(|count| count.clamp(3, MAX_SIDES));
        let mut shape = Shape::default();
        for step in 0..segments {
            let out = on_circle(step, segments);
            for side in 0..sides {
                let (sine, cosine) = (side as f32 / sides as f32 * TAU).sin_cos();
                let from_middle = (out * cosine + Vec3::Y * sine) * self.thickness;
                shape.vertex(out * self.radius + from_middle);
            }
        }
        for step in 0..segments {
            for side in 0..sides {
                let corners = [(0, 0), (1, 0), (1, 1), (0, 1)];
                shape.face(corners.map(|(right, up)| {
                    let (step, side) = (step + right, side + up);
                    let vertex = step % segments * sides + side % sides;
                    let uv = Vec2::new(
                        step as f32 / segments as f32,
                        1.0 - side as f32 / sides as f32,
                    );
                    (vertex, uv)
                }));
            }
        }
        shape.add_to(mesh, self.at)
    }
}
