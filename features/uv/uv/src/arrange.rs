use crate::common::{change, map_of, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use glam::Vec2;
use modeling_types::{Operation, OperationError};
use uv_types::{Packing, even_sizes, mark_seams, pack_map};

/// Arranges the islands of the selected faces in the image.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "uv.pack")]
pub struct Arrange {
    /// See [`Packing::margin`].
    pub margin: f32,
    /// See [`Packing::turns`].
    pub turns: bool,
    /// The image is as large on every island.
    pub evens_sizes: bool,
}

impl Default for Arrange {
    fn default() -> Self {
        let Packing { margin, turns } = Packing::default();
        Self {
            margin,
            turns,
            evens_sizes: false,
        }
    }
}

impl Operation for Arrange {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let packing = Packing {
            margin: self.margin,
            turns: self.turns,
        };
        change(mesh, |topology, uvs, faces| {
            if self.evens_sizes {
                even_sizes(mesh, topology, uvs, faces);
            }
            pack_map(mesh, topology, uvs, faces, &packing);
        })
    }
}

/// Resizes the islands of the selected faces for the image to be as large on all of them.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "uv.even_sizes")]
pub struct Evened;

impl Operation for Evened {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        change(mesh, |topology, uvs, faces| {
            even_sizes(mesh, topology, uvs, faces);
        })
    }
}

/// Puts the whole image on each selected face.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "uv.fill_each")]
pub struct FillEach;

impl Operation for FillEach {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        change(mesh, |_, uvs, faces| {
            for face in faces {
                let corners = mesh.face(*face);
                let count = corners.len() as f32;
                for (corner, place) in corners.indices().zip(0..) {
                    // The four corners of the image, or a circle in it.
                    uvs[corner as usize] = match corners.len() {
                        4 => [Vec2::Y, Vec2::ONE, Vec2::X, Vec2::ZERO][place],
                        _ => {
                            let turn = place as f32 / count * std::f32::consts::TAU;
                            Vec2::new(-turn.sin(), -turn.cos()) / 2.0 + 0.5
                        }
                    };
                }
            }
        })
    }
}

/// Marks seams around the islands of the selected faces, to unfold them again in the same way.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "uv.seams_from_islands")]
pub struct SeamsFromIslands;

impl Operation for SeamsFromIslands {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let faces = selected_faces(mesh)?;
        let uvs = mesh.values::<Vec2>(Domain::Corner, &map_of(mesh));
        let uvs = uvs.ok_or_else(|| OperationError::new("the mesh has no texture coordinates"))?;
        let mut changed = mesh.clone();
        let seams = changed.values_mut::<bool>(Domain::Edge, names::SEAM);
        mark_seams(mesh, &Topology::new(mesh), uvs, &faces, seams);
        Ok(changed)
    }
}
