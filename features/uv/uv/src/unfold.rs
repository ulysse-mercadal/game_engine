use crate::common::{map_of, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use modeling_types::{Operation, OperationError};
use uv_types::{Method, Packing, Unfolding, unfold};

/// Lays the selected faces flat, cut along the seams.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "uv.unfold")]
pub struct Unfold {
    pub method: Method,
    /// See [`Packing::margin`].
    pub margin: f32,
}

impl Default for Unfold {
    fn default() -> Self {
        Self {
            method: Method::default(),
            margin: Packing::default().margin,
        }
    }
}

impl Operation for Unfold {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let faces = selected_faces(mesh)?;
        let mut mesh = mesh.clone();
        let map = map_of(&mesh);
        let unfolding = Unfolding {
            method: self.method,
            packing: Packing {
                margin: self.margin,
                turns: true,
            },
        };
        unfold(&mut mesh, &map, &faces, &unfolding);
        Ok(mesh)
    }
}
