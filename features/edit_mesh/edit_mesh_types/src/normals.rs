//! Where light sees that the surface looks, at each corner of each face.

use crate::{Domain, EditMesh, Mix, Topology, names};
use glam::{Affine3A, Mat3, Vec3};
use std::collections::HashMap;
use std::sync::OnceLock;

/// A new face keeps the directions of the one that it comes from if both look almost the same way, or
/// the opposite one. This is how close they have to be, as a cosine.
const SAME_WAY: f32 = 0.2;

/// The directions that light sees at the corners of a mesh where the user chose some.
pub(crate) struct ChosenNormals {
    /// Whether the user chose the one of each corner.
    is_chosen: Vec<bool>,
    normals: Vec<Vec3>,
}

impl EditMesh {
    /// The direction that light sees at each corner: the one that was chosen, or the one that the
    /// shape gives.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    pub fn corner_normals(&self, topology: &Topology) -> Vec<Vec3> {
        let (parts, mut normals) = self.shape(topology);
        let Some(chosen) = self.values::<Vec3>(Domain::Corner, names::NORMAL) else {
            return normals;
        };
        for ((part, normal), chosen) in parts.into_iter().zip(&mut normals).zip(chosen) {
            if *chosen != Vec3::ZERO {
                let frame = self.frame(topology, part, *normal);
                *normal = (frame * *chosen).normalize_or(*normal);
            }
        }
        normals
    }

    /// The direction that the shape gives at each corner. Faces share it where they are smooth.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    pub fn shape_normals(&self, topology: &Topology) -> Vec<Vec3> {
        self.shape(topology).1
    }

    /// The [smooth part](Self::smooth_parts) of each corner, and the direction that the shape gives
    /// there.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    pub(crate) fn shape(&self, topology: &Topology) -> (Vec<u32>, Vec<Vec3>) {
        let faces = 0..self.count(Domain::Face) as u32;
        let faces: Vec<_> = faces.map(|face| self.face_normal(face)).collect();
        let parts = self.smooth_parts(topology);
        let mut sums = vec![Vec3::ZERO; parts.len()];
        for (corner, part) in (0..).zip(&parts) {
            let normal = faces[topology.corner_face(corner) as usize];
            sums[*part as usize] += normal * self.corner_angle(topology, corner);
        }
        let normals = (0..).zip(&parts).map(|(corner, part)| {
            let normal = sums[*part as usize];
            normal.normalize_or(faces[topology.corner_face(corner) as usize])
        });
        let normals = normals.collect();
        (parts, normals)
    }

    /// The vertex of each corner.
    pub fn corner_vertices(&self) -> Vec<u32> {
        self.corners.iter().map(|corner| corner.vertex).collect()
    }

    /// Gives a number to each corner, the same for those of a vertex that light goes smoothly
    /// between. It is the lowest corner among them.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    pub fn smooth_parts(&self, topology: &Topology) -> Vec<u32> {
        let mut groups = Groups::new(self.count(Domain::Corner));
        for edge in 0..self.count(Domain::Edge) as u32 {
            if let Some(sides) = self.smooth_sides(topology, edge) {
                for [one, other] in self.facing_corners(topology, sides) {
                    groups.join(one, other);
                }
            }
        }
        let corners = 0..self.count(Domain::Corner) as u32;
        corners.map(|corner| groups.find(corner)).collect()
    }

    /// Chooses the direction that light sees at some corners. They keep it from the direction that
    /// the shape gives, so they still follow the shape when it changes.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    /// * `chosen` - The corners, each with its direction. The one of the shape comes back with
    ///   `None`, or with a direction that has no length.
    pub fn set_normals(
        &mut self,
        topology: &Topology,
        chosen: impl IntoIterator<Item = (u32, Option<Vec3>)>,
    ) {
        let (parts, shape) = self.shape(topology);
        let chosen = chosen.into_iter().map(|(corner, normal)| {
            let normal = normal.map_or(Vec3::ZERO, Vec3::normalize_or_zero);
            let at = corner as usize;
            let frame = self.frame(topology, parts[at], shape[at]);
            (corner, frame.transpose() * normal)
        });
        let chosen: Vec<_> = chosen.collect();
        let normals = self.values_mut::<Vec3>(Domain::Corner, names::NORMAL);
        for (corner, normal) in chosen {
            normals[corner as usize] = normal;
        }
        if normals.iter().all(|normal| *normal == Vec3::ZERO) {
            self.remove_values(Domain::Corner, names::NORMAL);
        }
    }

    /// Whether the user chose the direction of each corner, or `None` if they chose nothing.
    fn chosen_normals(&self) -> Option<Vec<bool>> {
        let normals = self.values::<Vec3>(Domain::Corner, names::NORMAL)?;
        Some(normals.iter().map(|it| *it != Vec3::ZERO).collect())
    }

    /// Makes a change to how light goes over the surface, such as a sharp edge. The directions that
    /// were chosen stay the same. It returns what the change does.
    ///
    /// # Arguments
    ///
    /// * `change` - Makes the change. The corners stay the same.
    pub fn keep_normals<T>(&mut self, change: impl FnOnce(&mut Self) -> T) -> T {
        let Some(is_chosen) = self.chosen_normals() else {
            return change(self);
        };
        let topology = Topology::new(self);
        let normals = self.corner_normals(&topology);
        let result = change(self);
        let chosen = (0..).zip(normals).zip(is_chosen);
        let chosen = chosen.filter(|(_, is_chosen)| *is_chosen);
        self.set_normals(
            &topology,
            chosen.map(|((corner, it), _)| (corner, Some(it))),
        );
        result
    }

    /// Moves vertices. The details over the faces take the new size if all of them move. The directions that were chosen follow where all that is around a vertex
    /// moves, and stay at a right angle of what they were at a right angle of.
    ///
    /// # Arguments
    ///
    /// * `place` - Where they go, from where they are.
    /// * `moves` - Whether each vertex moves.
    pub fn transform(&mut self, place: Affine3A, moves: impl Fn(u32) -> bool) {
        let normals = self.moved_normals(place, &moves);
        for (vertex, position) in (0..).zip(self.positions_mut()) {
            if moves(vertex) {
                *position = place.transform_point3(*position);
            }
        }
        if let Some((topology, normals)) = normals {
            let normals = normals.into_iter();
            self.set_normals(&topology, normals.map(|(corner, it)| (corner, Some(it))));
        }
        let mut vertices = 0..self.count(Domain::Vertex) as u32;
        if let Some(relief) = self.relief.as_mut().filter(|_| vertices.all(moves)) {
            relief.scale(place.matrix3.determinant().cbrt());
        }
    }

    /// The directions that [`transform`](Self::transform) changes, once it is done. `None` if none
    /// was chosen.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the vertices go.
    /// * `moves` - Whether each vertex moves.
    fn moved_normals(
        &self,
        place: Affine3A,
        moves: impl Fn(u32) -> bool,
    ) -> Option<(Topology, Vec<(u32, Vec3)>)> {
        let is_chosen = self.chosen_normals()?;
        let topology = Topology::new(self);
        let faces = self.faces().map(|face| face.vertices().all(&moves));
        let faces: Vec<_> = faces.collect();
        let follows = (0..self.count(Domain::Vertex) as u32)
            .map(|vertex| topology.vertex_faces(vertex).all(|it| faces[it as usize]));
        let follows: Vec<_> = follows.collect();
        let turn = turn_of_normals(place.matrix3.into());
        let normals = (0..).zip(self.corner_normals(&topology)).zip(is_chosen);
        let normals = normals.filter(|((corner, _), is_chosen)| {
            *is_chosen && follows[self.corner_vertex(*corner) as usize]
        });
        let normals = normals.map(|((corner, normal), _)| (corner, turn * normal));
        let normals = normals.collect();
        Some((topology, normals))
    }

    /// Gives to this mesh the directions that were chosen in the one that it is made from. Faces that
    /// look the opposite way get the opposite directions, and those that look elsewhere get none.
    ///
    /// # Arguments
    ///
    /// * `source` - The mesh that this one is made from.
    /// * `known` - The directions of the source, that are computed if they are not there yet. `None` if none was chosen.
    /// * `corners` - What each corner is made from.
    /// * `faces` - What each face is made from.
    /// * `turns` - How some faces turned.
    pub(crate) fn take_normals(
        &mut self,
        source: &Self,
        known: &OnceLock<Option<ChosenNormals>>,
        corners: &[Mix],
        faces: &[Mix],
        turns: &HashMap<u32, Mat3>,
    ) {
        let known = known.get_or_init(|| {
            Some(ChosenNormals {
                is_chosen: source.chosen_normals()?,
                normals: source.corner_normals(&Topology::new(source)),
            })
        });
        let Some(ChosenNormals { is_chosen, normals }) = known else {
            return;
        };
        let turns = (0..).zip(faces).map(|(face, from)| {
            let turn = turns
                .get(&face)
                .map_or(Mat3::IDENTITY, |it| turn_of_normals(*it));
            let before = from
                .heaviest()
                .map_or(Vec3::ZERO, |it| source.face_normal(it as u32));
            turn * way(turn * before, self.face_normal(face))
        });
        let turns: Vec<_> = turns.collect();
        let topology = Topology::new(self);
        let normals = (0..).zip(corners).map(|(corner, mix)| {
            let is_chosen = mix.parts().any(|(from, _)| is_chosen[from as usize]);
            let turn = turns[topology.corner_face(corner) as usize];
            (
                corner,
                is_chosen.then(|| turn * mix.sum(|from| normals[from])),
            )
        });
        let normals: Vec<_> = normals.collect();
        self.set_normals(&topology, normals);
    }

    /// The axes that the directions chosen for a smooth part are along: towards the inside of its
    /// first face, along the border of this face, and where the shape looks. All the corners of the part
    /// have the same axes, so those that share a direction still do when the shape changes.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    /// * `corner` - The corner that stands for the part.
    /// * `normal` - The direction that the shape gives there.
    fn frame(&self, topology: &Topology, corner: u32, normal: Vec3) -> Mat3 {
        let normal = normal.normalize_or(Vec3::Y);
        let place = |corner| self.position(self.corner_vertex(corner));
        let along = place(topology.next(corner)) - place(topology.previous(corner));
        let inside = normal.cross(along).normalize_or_zero();
        let inside = match inside == Vec3::ZERO {
            true => normal.any_orthonormal_vector(),
            false => inside,
        };
        Mat3::from_cols(inside, normal.cross(inside), normal)
    }

    /// The corners that start both sides of an edge, or `None` if light does not go
    /// smoothly over it or if it does not have two sides.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    /// * `edge` - The edge.
    fn smooth_sides(&self, topology: &Topology, edge: u32) -> Option<[u32; 2]> {
        let sides: [u32; 2] = topology.edge_corners(edge).try_into().ok()?;
        let is_sharp: bool = self.value(Domain::Edge, names::SHARP, edge);
        let mut faces = sides.iter().map(|corner| topology.corner_face(*corner));
        let are_smooth = faces.all(|face| self.value(Domain::Face, names::SMOOTH, face));
        (are_smooth && !is_sharp).then_some(sides)
    }

    /// The angle between both sides of a corner, in radians. Zero if one of them has no
    /// length.
    ///
    /// # Arguments
    ///
    /// * `topology` - The topology of this mesh.
    /// * `corner` - The corner.
    pub fn corner_angle(&self, topology: &Topology, corner: u32) -> f32 {
        let place = |corner| self.position(self.corner_vertex(corner));
        let center = place(corner);
        let before = place(topology.previous(corner)) - center;
        let after = place(topology.next(corner)) - center;
        match before.length_squared() * after.length_squared() > 0.0 {
            true => before.angle_between(after),
            false => 0.0,
        }
    }
}

/// How directions at a right angle of a surface turn, when its points do.
///
/// # Arguments
///
/// * `turn` - What turns, stretches or reflects the points.
fn turn_of_normals(turn: Mat3) -> Mat3 {
    let [x, y, z] = [turn.x_axis, turn.y_axis, turn.z_axis];
    Mat3::from_cols(y.cross(z), z.cross(x), x.cross(y))
}

/// Whether a new face looks the same way as the one that it comes from: 1, the opposite way: -1, or
/// elsewhere: 0. A face without an area looks the same way as every other.
///
/// # Arguments
///
/// * `before` - The direction of the face that it comes from.
/// * `after` - Its own direction.
fn way(before: Vec3, after: Vec3) -> f32 {
    let same = before.normalize_or_zero().dot(after);
    match before == Vec3::ZERO || after == Vec3::ZERO {
        true => 1.0,
        false if same.abs() < SAME_WAY => 0.0,
        false => same.signum(),
    }
}

/// Puts items together, two by two.
struct Groups(Vec<u32>);

impl Groups {
    /// Each item starts alone in its group.
    ///
    /// # Arguments
    ///
    /// * `count` - How many items there are.
    fn new(count: usize) -> Self {
        Self((0..count as u32).collect())
    }

    /// The item that stands for the group.
    ///
    /// # Arguments
    ///
    /// * `item` - An item of the group.
    fn find(&mut self, mut item: u32) -> u32 {
        while self.0[item as usize] != item {
            let above = self.0[item as usize];
            self.0[item as usize] = self.0[above as usize];
            item = above;
        }
        item
    }

    /// Makes one group of two.
    ///
    /// # Arguments
    ///
    /// * `one` - An item of the first group.
    /// * `other` - An item of the other group.
    fn join(&mut self, one: u32, other: u32) {
        let (one, other) = (self.find(one), self.find(other));
        self.0[one.max(other) as usize] = one.min(other);
    }
}
