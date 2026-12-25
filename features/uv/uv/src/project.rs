use crate::common::change;
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use mesh_tools_types::Selection;
use modeling_types::{Operation, OperationError};
use uv_types::{Axis, Packing, fit, pack_map, project_around, project_box, project_smart};

/// Cuts the selected faces where they turn, without the need of seams.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "uv.project_smart")]
pub struct ProjectSmart {
    /// Faces that turn by less stay together. In radians.
    pub angle: f32,
    /// See [`Packing::margin`].
    pub margin: f32,
}

impl Default for ProjectSmart {
    fn default() -> Self {
        Self {
            angle: 66.0_f32.to_radians(),
            margin: Packing::default().margin,
        }
    }
}

impl Operation for ProjectSmart {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let packing = Packing {
            margin: self.margin,
            turns: true,
        };
        change(mesh, |topology, uvs, faces| {
            project_smart(mesh, topology, uvs, faces, self.angle);
            pack_map(mesh, topology, uvs, faces, &packing);
        })
    }
}

/// Projects an image from the six sides of a box.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "uv.project_box")]
pub struct ProjectBox {
    /// The length that a whole image covers.
    pub size: f32,
}

impl Default for ProjectBox {
    fn default() -> Self {
        Self { size: 1.0 }
    }
}

impl Operation for ProjectBox {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if self.size <= 0.0 || !self.size.is_finite() {
            return Err(OperationError::new("the size must be above zero"));
        }
        change(mesh, |_, uvs, faces| {
            project_box(mesh, uvs, faces, self.size);
        })
    }
}

/// Wraps an image around the selected faces, like a label on a can or a map on a globe.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "uv.project_around")]
pub struct ProjectAround {
    pub axis: Axis,
    /// Like on a globe.
    pub is_round: bool,
}

impl Operation for ProjectAround {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        change(mesh, |_, uvs, faces| {
            project_around(mesh, uvs, faces, self.axis, self.is_round);
        })
    }
}

/// Projects an image from the front of the selected faces.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "uv.project_flat")]
pub struct ProjectFlat;

impl Operation for ProjectFlat {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let normal = Selection::of(mesh).normal(mesh);
        change(mesh, |_, uvs, faces| {
            uv_types::project_flat(mesh, uvs, faces, Axis::upright(normal));
            fit(mesh, uvs, faces);
        })
    }
}
