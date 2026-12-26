//! What gives the same detail everywhere.

use crate::common::{agreeing_with_faces, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use mesh_detail_types::{Detail, DetailSurface, MOST_TRIANGLES};
use modeling_types::{Operation, OperationError};
use std::sync::Arc;

/// Cuts the edges of the selected faces that are too long and merges those that are too short, so that all the triangles are
/// about as large. The shape stays as it is where it is cut. The borders of the surface, of the materials, of the groups and
/// of the parts of the texture stay in place. The values of the vertices, the corners and the faces follow.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.even_detail")]
pub struct EvenDetail {
    /// The longest edge, in the space of the mesh. An edge is too short below 40 % of it.
    pub longest: f32,
    /// Cuts the edges that are too long.
    pub cuts: bool,
    /// Merges the ends of those that are too short.
    pub merges: bool,
}

impl Default for EvenDetail {
    fn default() -> Self {
        Self {
            longest: 0.05,
            cuts: true,
            merges: true,
        }
    }
}

impl Operation for EvenDetail {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        if !self.cuts && !self.merges {
            return Err(OperationError::new("it has to cut edges or to merge some"));
        }
        let areas = (0..).zip(&selection.faces).filter(|(_, is_on)| **is_on);
        let areas = areas.map(|(face, _)| mesh.face_area_normal(face).length());
        let count = areas.sum::<f32>() / (self.longest * self.longest);
        let too_small = OperationError::new("the size is too small for this mesh");
        let is_right = self.longest > 0.0 && (count <= MOST_TRIANGLES as f32 || !self.cuts);
        if !is_right {
            return Err(too_small);
        }
        let mut surface = DetailSurface::new(Arc::new(mesh.clone()));
        let detail = Detail {
            longest: self.longest,
            cuts: self.cuts,
            merges: self.merges,
        };
        surface.refine_all(&detail, |surface, triangle| {
            let face = surface.face(triangle);
            face.is_some_and(|face| selection.faces[face as usize])
        });
        if self.cuts && surface.triangle_count() >= MOST_TRIANGLES {
            return Err(too_small);
        }
        Ok(agreeing_with_faces(surface.mesh()))
    }
}
