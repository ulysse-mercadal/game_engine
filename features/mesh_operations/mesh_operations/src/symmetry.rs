//! What makes both sides of the middle of the object the same.

use crate::common::{agreeing, selected, with_selection};
use crate::faces::turned;
use crate::plane::{Plane, cut_along};
use crate::select::Axis;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use engine_api::ecs::Component;
use glam::{Affine3A, Mat3, Vec3};
use mesh_tools_types::{Kept, Nearest, Selection, swap_groups};
use modeling_types::{Operation, OperationError};
use std::collections::HashMap;

/// What puts points on the other side of the origin.
///
/// # Arguments
///
/// * `axis` - The axis that goes through the mirror.
fn reflection(axis: Axis) -> Mat3 {
    let mut sizes = Vec3::ONE;
    sizes[axis as usize] = -1.0;
    Mat3::from_diagonal(sizes)
}

/// One side of the middle of the object.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Half {
    /// Where the numbers of the axis are below 0.
    #[default]
    Below,
    /// Where they are above 0.
    Above,
}

impl Half {
    /// What makes the numbers of this side positive.
    fn sign(self) -> f32 {
        match self {
            Self::Below => -1.0,
            Self::Above => 1.0,
        }
    }
}

/// Replaces one side of what is selected with the reflection of the other one. What goes through the
/// middle of the object is cut there.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.symmetrize")]
pub struct Symmetrize {
    /// The one that goes through the mirror.
    pub axis: Axis,
    /// The side that stays, and that the other one becomes like.
    pub keeps: Half,
    /// Vertices closer than this to the mirror go on it, in meters.
    pub merge_closer_than: f32,
}

impl Default for Symmetrize {
    fn default() -> Self {
        Self {
            axis: Axis::X,
            keeps: Half::Below,
            merge_closer_than: 0.0001,
        }
    }
}

impl Operation for Symmetrize {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let axis = self.axis as usize;
        let near = self.merge_closer_than.max(0.0);
        let mut mesh = mesh.clone();
        let positions = mesh.positions_mut();
        for vertex in selection.elements(Domain::Vertex) {
            let away = &mut positions[vertex as usize][axis];
            if away.abs() <= near {
                *away = 0.0;
            }
        }
        let plane = Plane {
            normal: Vec3::AXES[axis],
            offset: 0.0,
            near: 0.0,
        };
        let mut cut = cut_along(&mesh, &selection, plane).mesh;
        for place in &mut cut.positions_mut()[mesh.count(Domain::Vertex)..] {
            place[axis] = 0.0;
        }
        let half = self.half_of(&cut);
        if Selection::of(&half).is_empty() {
            return Err(OperationError::new("nothing is selected on this side"));
        }
        Ok(agreeing(self.with_reflection(&half)))
    }
}

impl Symmetrize {
    /// The mesh without what is selected on the side that leaves. Nothing goes through the mirror.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn half_of(&self, mesh: &EditMesh) -> EditMesh {
        let selection = Selection::of(mesh);
        let axis = self.axis as usize;
        let away = |vertex: u32| mesh.position(vertex)[axis] * self.keeps.sign();
        let is_beyond = |vertices: &mut dyn Iterator<Item = u32>| {
            let farthest = vertices.map(away);
            let farthest = farthest.max_by(|a, b| a.abs().total_cmp(&b.abs()));
            farthest.is_some_and(|away| away < 0.0)
        };
        let faces = mesh.faces().zip(&selection.faces);
        let faces: Vec<_> = faces
            .map(|(face, is_selected)| !is_selected || !is_beyond(&mut face.vertices()))
            .collect();
        let edges = mesh.edges().iter().zip(&selection.edges);
        let edges: Vec<_> = edges
            .map(|(ends, is_selected)| !is_selected || !is_beyond(&mut ends.iter().copied()))
            .collect();
        let vertices = (0..).zip(&selection.vertices);
        let vertices: Vec<_> = vertices
            .map(|(vertex, is_selected)| !is_selected || away(vertex) >= 0.0)
            .collect();
        let kept = Kept {
            vertices,
            edges,
            faces,
        };
        kept.with_needs(mesh).of(mesh)
    }

    /// The mesh with the reflection of what is selected, on the other side of the mirror.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What [`half_of`](Self::half_of) gives.
    fn with_reflection(&self, mesh: &EditMesh) -> EditMesh {
        let selection = Selection::of(mesh);
        let axis = self.axis as usize;
        let is_on_mirror = |vertex: u32| mesh.position(vertex)[axis] == 0.0;
        let mut builder = MeshBuilder::new(mesh);
        builder.copy_all(|place| place);
        let first = builder.vertex_count() as u32;
        let others = (0..mesh.count(Domain::Vertex) as u32).map(|vertex| {
            if is_on_mirror(vertex) || !selection.vertices[vertex as usize] {
                return vertex;
            }
            let mut place = mesh.position(vertex);
            place[axis] = -place[axis];
            builder.vertex(place, Mix::copy(vertex))
        });
        let others: Vec<_> = others.collect();
        let other = |vertex: u32| others[vertex as usize];
        for edge in selection.elements(Domain::Edge) {
            let ends = mesh.edges()[edge as usize];
            builder.edge(ends.map(other), Mix::copy(edge));
        }
        for face in selection.elements(Domain::Face) {
            let corners = mesh.face(face);
            if corners.vertices().all(is_on_mirror) {
                continue;
            }
            let corners = corners.vertices().zip(corners.indices()).rev();
            let corners = corners.map(|(vertex, corner)| (other(vertex), Mix::copy(corner)));
            if let Some(other) = builder.face(corners, Mix::copy(face)) {
                builder.turn_normals(other, reflection(self.axis));
            }
        }
        let mut whole = builder.finish();
        swap_groups(&mut whole, |vertex| {
            if vertex >= first {
                return 1.0;
            }
            let is_shared = is_on_mirror(vertex) && selection.vertices[vertex as usize];
            f32::from(is_shared) / 2.0
        });
        whole
    }
}

/// Which side vertices follow to be at the same place as their reflection.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Meeting {
    /// Both sides go half of the way.
    #[default]
    Middle,
    /// Only the vertices above 0 move.
    Below,
    /// Only the vertices below 0 move.
    Above,
}

/// Puts each selected vertex at the same place as the reflection of the one across the middle of the
/// object, when they are almost there. Only those that found no other one stay selected. Vertices at
/// the same place stay together.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.snap_to_symmetry")]
pub struct SnapToSymmetry {
    /// The one that goes through the mirror.
    pub axis: Axis,
    /// The side that does not move.
    pub follows: Meeting,
    /// How far from each other they can be, in meters.
    pub closer_than: f32,
}

impl Default for SnapToSymmetry {
    fn default() -> Self {
        Self {
            axis: Axis::X,
            follows: Meeting::Middle,
            closer_than: 0.05,
        }
    }
}

impl Operation for SnapToSymmetry {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let axis = self.axis as usize;
        let reflected = |mut place: Vec3| {
            place[axis] = -place[axis];
            place
        };
        let mut first_at = HashMap::new();
        let firsts = selection.elements(Domain::Vertex).map(|vertex| {
            let key = (mesh.position(vertex) + 0.0).to_array().map(f32::to_bits);
            (vertex, *first_at.entry(key).or_insert(vertex))
        });
        let firsts: Vec<_> = firsts.collect();
        let points = first_at.into_values();
        let points: Vec<_> = points
            .map(|vertex| (mesh.position(vertex), vertex))
            .collect();
        let near = Nearest::new(points.clone());
        let across = points.into_iter().filter_map(|(place, vertex)| {
            let other = near.find(reflected(place), self.closer_than)?;
            Some((vertex, other))
        });
        let across: HashMap<_, _> = across.collect();
        let mut moved = mesh.clone();
        let mut is_alone = selection.vertices.clone();
        for (vertex, first) in firsts {
            let other = across.get(&first).copied();
            let Some(other) = other.filter(|it| across.get(it) == Some(&first)) else {
                continue;
            };
            let own = mesh.position(vertex);
            let wanted = reflected(mesh.position(other));
            let place = match self.follows {
                Meeting::Middle => own.midpoint(wanted),
                _ if first == other => own.midpoint(wanted),
                Meeting::Below if own[axis] > 0.0 => wanted,
                Meeting::Above if own[axis] < 0.0 => wanted,
                _ => own,
            };
            moved.positions_mut()[vertex as usize] = place;
            is_alone[vertex as usize] = false;
        }
        let selection = Selection::of_vertices(&moved, |vertex| is_alone[vertex as usize]);
        Ok(with_selection(moved, &selection))
    }
}

/// The point that a mirror goes through.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MirrorPlace {
    /// The middle of what is selected.
    #[default]
    Selection,
    /// The origin of the object.
    Origin,
}

/// Turns what is selected into its reflection. The faces still look outside.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.mirror")]
pub struct MirrorSelected {
    /// The one that goes through the mirror.
    pub axis: Axis,
    /// Where the mirror is.
    pub place: MirrorPlace,
}

impl Operation for MirrorSelected {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let axis = self.axis as usize;
        let middle = match self.place {
            MirrorPlace::Selection => selection.center(mesh)[axis],
            MirrorPlace::Origin => 0.0,
        };
        let mut mesh = turned(mesh, &selection.faces);
        let mut offset = Vec3::ZERO;
        offset[axis] = 2.0 * middle;
        let place = Affine3A::from_mat3_translation(reflection(self.axis), offset);
        mesh.transform(place, |vertex| selection.vertices[vertex as usize]);
        Ok(mesh)
    }
}
