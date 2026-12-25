use crate::common::selected;
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use mesh_tools_types::{Bevel, BevelTarget, bevel};
use modeling_types::{Gesture, Operation, OperationError};

/// Cuts the selected edges, to make them round.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.bevel_edges")]
pub struct BevelEdges {
    pub width: f32,
    pub segments: u32,
    /// 0.5 is round, 0.25 flat.
    pub profile: f32,
    /// Stops before faces go over each other.
    pub clamps: bool,
}

/// Cuts the selected corners.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.bevel_vertices")]
pub struct BevelVertices {
    pub width: f32,
    pub segments: u32,
    /// 0.5 is round, 0.25 flat.
    pub profile: f32,
    /// Stops before faces go over each other.
    pub clamps: bool,
}

impl Default for BevelEdges {
    fn default() -> Self {
        Self {
            width: 0.0,
            segments: 1,
            profile: 0.5,
            clamps: true,
        }
    }
}

impl Default for BevelVertices {
    fn default() -> Self {
        Self {
            width: 0.0,
            segments: 1,
            profile: 0.5,
            clamps: true,
        }
    }
}

/// The wheel adds segments.
fn segments(start: u32, gesture: &Gesture) -> u32 {
    start.saturating_add_signed(gesture.scrolled).clamp(1, 100)
}

impl Operation for BevelEdges {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            width: gesture.size(),
            segments: segments(self.segments, gesture),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        if !selection.edges.contains(&true) {
            return Err(OperationError::new("no edge is selected"));
        }
        let settings = Bevel {
            target: BevelTarget::Edges,
            width: self.width,
            segments: self.segments.clamp(1, 100),
            profile: self.profile,
            is_clamped: self.clamps,
        };
        let weight = |edge| f32::from(selection.edges[edge as usize]);
        Ok(bevel(mesh, &settings, weight))
    }
}

impl Operation for BevelVertices {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            width: gesture.size(),
            segments: segments(self.segments, gesture),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let settings = Bevel {
            target: BevelTarget::Vertices,
            width: self.width,
            segments: self.segments.clamp(1, 100),
            profile: self.profile,
            is_clamped: self.clamps,
        };
        let weight = |vertex| f32::from(selection.vertices[vertex as usize]);
        Ok(bevel(mesh, &settings, weight))
    }
}
