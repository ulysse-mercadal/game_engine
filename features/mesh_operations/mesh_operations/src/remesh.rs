//! What makes the whole mesh again, with faces of another size.

use crate::common::{agreeing_with_faces, with_selection};
use crate::select::Axis;
use crate::symmetry::Symmetrize;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use mesh_levels_types::{base_of, with_level_count};
use mesh_quads_types::{QuadSettings, squared};
use mesh_tools_types::{
    CrossedLines, MeshRays, Selection, flatten, hide_faces, in_parallel, triangulate_faces,
};
use mesh_voxels_types::{Shape, Voxels, remeshed};
use modeling_types::{Operation, OperationError};
use std::borrow::Cow;
use std::f32::consts::FRAC_PI_4;

/// Makes the surface of the whole mesh again from small cubes of the same size, whatever is selected. The mesh needs a
/// volume: its holes are closed as well as they can be, and what is inside of it is gone. The mask, the groups, the
/// materials and the colors of the vertices follow. The texture coordinates, the marks of
/// the edges and the directions that were chosen for the light are lost.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.remesh_voxels")]
pub struct RemeshVoxels {
    /// The size of a cube, in the space of the mesh. The new faces are about as large.
    pub size: f32,
    /// Makes a single face of those that are in the same plane, up to this angle in radians. All the faces are as small
    /// without it.
    pub flattens: Option<f32>,
    /// Puts the new vertices back on the old surface. Without it, the shape is softer and a little smaller.
    pub keeps_volume: bool,
}

impl Default for RemeshVoxels {
    fn default() -> Self {
        Self {
            size: 0.05,
            flattens: None,
            keeps_volume: true,
        }
    }
}

impl Operation for RemeshVoxels {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        without_details(mesh, |base| self.remade(base))
    }
}

impl RemeshVoxels {
    /// The new mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The old one, without details.
    ///
    /// # Errors
    ///
    /// Fails if the mesh has no face or no volume, or if the size is too small for it.
    fn remade(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if mesh.count(Domain::Face) == 0 {
            return Err(OperationError::new("the mesh has no face"));
        }
        let voxels = Voxels {
            shape: Shape::Smooth,
            size: self.size,
            sharpness: 0.0,
        };
        let made = remeshed(mesh, &voxels);
        let mut made = made.map_err(|error| OperationError::new(error.to_string()))?;
        if self.keeps_volume {
            put_on(&mut made, mesh, self.size);
        }
        if let Some(angle) = self.flattens {
            made = with_large_faces(&made, angle.max(0.0));
        }
        Ok(agreeing_with_faces(hidden_with_faces(made)))
    }
}

/// Makes the surface of the whole mesh again with faces of four sides that follow its shape, whatever is selected. All of
/// them are about as large. Its holes and its parts stay. The mask, the groups, the materials and the colors of the vertices
/// follow. The texture coordinates, the marks of the edges and the directions that were chosen for the light are lost.
/// With a mirror, what is hidden is shown again and everything is selected.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.remesh_quads")]
pub struct RemeshQuads {
    /// About how many faces to make.
    pub count: u32,
    /// The edges stay in place from this angle between their faces, in radians, as well as those that are marked as sharp.
    /// None of them does without it. The borders of the surface always stay.
    pub sharp: Option<f32>,
    /// Makes both sides of the middle of the object the same along X. The one below 0 replaces the other one.
    pub x: bool,
    /// The same along Y.
    pub y: bool,
    /// The same along Z.
    pub z: bool,
    /// Whether the light is smooth across the new faces. They all look flat without it.
    pub is_smooth: bool,
    /// Another number gives other faces.
    pub seed: u32,
}

impl Default for RemeshQuads {
    fn default() -> Self {
        Self {
            count: 4000,
            sharp: Some(FRAC_PI_4),
            x: false,
            y: false,
            z: false,
            is_smooth: true,
            seed: 0,
        }
    }
}

impl Operation for RemeshQuads {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        without_details(mesh, |base| self.remade(base))
    }
}

impl RemeshQuads {
    /// The new mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The old one, without details.
    ///
    /// # Errors
    ///
    /// Fails if the mesh has no surface, or if nothing is on the side of a mirror that stays.
    fn remade(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let axes = [(self.x, Axis::X), (self.y, Axis::Y), (self.z, Axis::Z)];
        let mirrors = axes.into_iter().filter(|(is_used, _)| *is_used);
        let mirrors = mirrors.map(|(_, axis)| Symmetrize {
            axis,
            ..Symmetrize::default()
        });
        let mirrors: Vec<_> = mirrors.collect();
        let settings = QuadSettings {
            count: (self.count >> mirrors.len()).max(1) as usize,
            sharp: self.sharp,
            mirror: [self.x, self.y, self.z],
            seed: self.seed,
        };
        let part = match mirrors.is_empty() {
            true => Cow::Borrowed(mesh),
            false => Cow::Owned(part_of(mesh, &mirrors)?),
        };
        let made = squared(&part, &settings);
        let made = made.map_err(|error| OperationError::new(error.to_string()))?;
        let mut made = mirrors.iter().fold(made, |mut made, mirror| {
            mirror.leave_only_borders(&mut made);
            all_selected(mirror.with_reflection(&all_selected(made)))
        });
        made.values_mut::<bool>(Domain::Face, names::SMOOTH)
            .fill(self.is_smooth);
        Ok(agreeing_with_faces(hidden_with_faces(made)))
    }
}

/// Makes a mesh again from its base, which has what is painted on its details. The new one has as many levels, all flat.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `remade` - Makes the new mesh from the base.
///
/// # Errors
///
/// Fails if `remade` does.
fn without_details(
    mesh: &EditMesh,
    remade: impl Fn(&EditMesh) -> Result<EditMesh, OperationError>,
) -> Result<EditMesh, OperationError> {
    match mesh.relief() {
        Some(relief) => {
            let made = remade(&base_of(mesh))?;
            Ok(with_level_count(&made, relief.level_count()))
        }
        None => remade(mesh),
    }
}

/// The part of a mesh that makes all of it with its reflections.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `mirrors` - What makes the reflections.
///
/// # Errors
///
/// Fails if nothing is on the side of a mirror that stays.
fn part_of(mesh: &EditMesh, mirrors: &[Symmetrize]) -> Result<EditMesh, OperationError> {
    let flat = triangulate_faces(mesh, |_| true);
    mirrors.iter().try_fold(flat, |part, mirror| {
        let half = mirror.half(&all_selected(part))?;
        Ok(mirror.without_walls(&half))
    })
}

/// A mesh with nothing hidden and everything selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn all_selected(mut mesh: EditMesh) -> EditMesh {
    for domain in [Domain::Vertex, Domain::Edge, Domain::Face] {
        mesh.remove_values(domain, names::HIDDEN);
    }
    let all = Selection::of_vertices(&mesh, |_| true);
    with_selection(mesh, &all)
}

/// A mesh whose edges and vertices are hidden when all their faces are.
///
/// # Arguments
///
/// * `mesh` - The mesh, where the right faces are hidden.
fn hidden_with_faces(mut mesh: EditMesh) -> EditMesh {
    let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
    if let Some(hidden) = hidden.map(<[bool]>::to_vec) {
        let topology = Topology::new(&mesh);
        hide_faces(&mut mesh, &topology, &hidden);
    }
    mesh
}

/// Moves the vertices of a mesh to the closest place of another surface.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `surface` - The one that has the surface.
/// * `longest` - How far a vertex can go. The others stay where they are.
fn put_on(mesh: &mut EditMesh, surface: &EditMesh, longest: f32) {
    let rays = MeshRays::whole(surface);
    let places = in_parallel(mesh.count(Domain::Vertex), |vertex| {
        let place = mesh.position(vertex as u32);
        let nearest = rays.nearest(place, longest);
        nearest.map_or(place, |nearest| nearest.place)
    });
    mesh.positions_mut().copy_from_slice(&places);
}

/// The same mesh with larger faces where it is flat. What the user sculpts with stays: the borders of the groups and of what
/// is hidden, and the faces where the mask changes.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `angle` - The largest one between two faces that become one, in radians.
fn with_large_faces(mesh: &EditMesh, angle: f32) -> EditMesh {
    let topology = Topology::new(mesh);
    let mask = mesh.values::<f32>(Domain::Vertex, names::MASK);
    let look = |face: u32| {
        let group: i32 = mesh.value(Domain::Face, names::GROUP, face);
        let is_hidden: bool = mesh.value(Domain::Face, names::HIDDEN, face);
        (group, is_hidden)
    };
    let has_one_mask = |edge: u32| {
        let Some(mask) = mask else {
            return true;
        };
        let first = mask[mesh.edges()[edge as usize][0] as usize];
        let faces = topology.edge_faces(edge);
        let mut vertices = faces.flat_map(|face| mesh.face(face).vertices());
        vertices.all(|vertex| mask[vertex as usize] == first)
    };
    flatten(mesh, angle, CrossedLines::default(), |domain, index| {
        let mut looks = topology.edge_faces(index).map(look);
        let first = looks.next();
        domain != Domain::Edge || looks.all(|look| Some(look) == first) && has_one_mask(index)
    })
}
