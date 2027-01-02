//! What makes both sides of the middle of the object the same.

use crate::common::{agreeing, selected, with_selection};
use crate::faces::turned;
use crate::plane::{Plane, cut_along, without_side};
use crate::select::Axis;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Relief, Topology};
use engine_api::ecs::Component;
use glam::{Affine3A, Mat3, Vec3};
use mesh_tools_types::{Nearest, Selection, keep_faces, swap_groups};
use modeling_types::{Operation, OperationError};
use std::collections::HashMap;
use std::iter::repeat_n;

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
        Ok(agreeing(self.with_reflection(&self.half(mesh)?)))
    }
}

impl Symmetrize {
    /// The mesh without the side of what is selected that does not stay. It ends right on the mirror.
    /// What other faces keep on this side is not selected anymore.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    ///
    /// # Errors
    ///
    /// Fails if nothing is selected, or if nothing of it is on the side that stays.
    pub(crate) fn half(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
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
        let away = |vertex: u32| cut.position(vertex)[axis] * self.keeps.sign();
        let half = without_side(&cut, away, |away| away < 0.0);
        let mut selection = Selection::of(&half);
        let away = |vertex: u32| half.position(vertex)[axis] * self.keeps.sign();
        if !selection.elements(Domain::Vertex).any(|it| away(it) > 0.0) {
            return Err(OperationError::new("there is nothing on this side"));
        }
        let stays = |vertex: u32| away(vertex) >= 0.0;
        for (vertex, is_selected) in (0..).zip(&mut selection.vertices) {
            *is_selected &= stays(vertex);
        }
        for (ends, is_selected) in half.edges().iter().zip(&mut selection.edges) {
            *is_selected &= ends.iter().copied().all(stays);
        }
        for (face, is_selected) in half.faces().zip(&mut selection.faces) {
            *is_selected &= face.vertices().all(stays);
        }
        Ok(with_selection(half, &selection))
    }

    /// The half that stays without the faces that lie on the mirror. They would be inside of the whole mesh.
    ///
    /// # Arguments
    ///
    /// * `half` - The half that stays.
    pub(crate) fn without_walls(&self, half: &EditMesh) -> EditMesh {
        let axis = self.axis as usize;
        keep_faces(half, |face| {
            let mut vertices = half.face(face).vertices();
            vertices.any(|vertex| half.position(vertex)[axis] != 0.0)
        })
    }

    /// Moves what is on the mirror a little, but its borders: nothing else is shared with the reflection.
    ///
    /// # Arguments
    ///
    /// * `half` - The half that stays.
    pub(crate) fn leave_only_borders(&self, half: &mut EditMesh) {
        /// How far they go, as a part of the size of the mesh.
        const AWAY: f32 = 1e-5;
        let axis = self.axis as usize;
        let topology = Topology::new(half);
        let mut is_border = vec![false; half.count(Domain::Vertex)];
        for (edge, ends) in (0..).zip(half.edges()) {
            if topology.edge_faces(edge).count() == 1 {
                ends.iter().for_each(|end| is_border[*end as usize] = true);
            }
        }
        let places = half.positions().iter();
        let size = places
            .map(|place| place.abs().max_element())
            .fold(0.0, f32::max);
        for (place, is_border) in half.positions_mut().iter_mut().zip(is_border) {
            if place[axis] == 0.0 && !is_border {
                place[axis] = self.keeps.sign() * size * AWAY;
            }
        }
    }

    /// The mesh with the reflection of what is selected, on the other side of the mirror.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The half that stays.
    pub(crate) fn with_reflection(&self, mesh: &EditMesh) -> EditMesh {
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
        let mut mesh = mesh.clone();
        let mut offset = Vec3::ZERO;
        offset[axis] = 2.0 * middle;
        let place = Affine3A::from_mat3_translation(reflection(self.axis), offset);
        mesh.transform(place, |vertex| selection.vertices[vertex as usize]);
        let has_details_out = !selection.vertices.contains(&false);
        looking_outside(&mesh, &selection.faces, has_details_out)
    }
}

/// A mesh once a mirror moved some of its faces: they look inside, and this makes them look outside again.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `faces` - Whether the mirror moved each face.
/// * `has_details_out` - Whether the details of these faces are on the right side already, as
///   [`EditMesh::transform`] does when the whole mesh moves.
///
/// # Errors
///
/// Fails if the details of the mesh are not for it.
pub(crate) fn looking_outside(
    mesh: &EditMesh,
    faces: &[bool],
    has_details_out: bool,
) -> Result<EditMesh, OperationError> {
    let mut mesh = turned(mesh, faces);
    if !has_details_out {
        turn_details_out(&mut mesh, faces)?;
    }
    Ok(mesh)
}

/// Puts the details of some faces on the other side of the surface. Those of a face that is turned over stay on the
/// same side as before, but a mirror also turns the surface: [`EditMesh::transform`] only knows it when the whole mesh moves.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `faces` - Whether to change the details of each face.
///
/// # Errors
///
/// Fails if the details are not for this mesh.
fn turn_details_out(mesh: &mut EditMesh, faces: &[bool]) -> Result<(), OperationError> {
    let Some(mut relief) = mesh.relief().cloned() else {
        return Ok(());
    };
    let corners = mesh.faces().zip(faces);
    let corners = corners.flat_map(|(face, is_turned)| repeat_n(*is_turned, face.len()));
    let corners: Vec<_> = corners.collect();
    for level in 1..=relief.level_count() {
        let points = corners.iter();
        let points = points.flat_map(|is_turned| repeat_n(*is_turned, Relief::points(level)));
        let offsets = relief.offsets(level).iter().zip(points);
        let offsets = offsets.map(|(offset, is_turned)| match is_turned {
            true => offset.with_z(-offset.z),
            false => *offset,
        });
        let offsets = offsets.collect();
        relief.set_offsets(level, offsets);
    }
    let fits = mesh.set_relief(Some(relief));
    fits.map_err(|error| OperationError::new(error.to_string()))
}
