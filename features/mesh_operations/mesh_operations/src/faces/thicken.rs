use crate::common::{agreeing, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use mesh_tools_types::{Bars, Shell, bars, shell};
use modeling_types::{Gesture, Operation, OperationError};

/// Gives a thickness to the selected faces: a second surface goes behind them, and is linked to
/// their border.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.solidify")]
pub struct SolidifyFaces {
    /// From one surface to the other, in meters. Below 0, it goes in front.
    pub thickness: f32,
}

impl Default for SolidifyFaces {
    fn default() -> Self {
        Self { thickness: 0.01 }
    }
}

impl Operation for SolidifyFaces {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            thickness: gesture.typed.unwrap_or(gesture.away),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let how = Shell {
            thickness: self.thickness,
            offset: -1.0,
            fills_rim: true,
        };
        Ok(shell(mesh, how, |face| selection.faces[face as usize]))
    }
}

/// Puts bars along the edges of the selected faces.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.wireframe")]
pub struct WireframeFaces {
    /// The width of the bars, in meters.
    pub thickness: f32,
    /// Leaves out the faces, to see through.
    pub replaces: bool,
}

impl Default for WireframeFaces {
    fn default() -> Self {
        Self {
            thickness: 0.02,
            replaces: true,
        }
    }
}

impl Operation for WireframeFaces {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            thickness: gesture.typed.unwrap_or(gesture.away).max(0.0),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let how = Bars {
            thickness: self.thickness,
            replaces: self.replaces,
        };
        Ok(agreeing(bars(mesh, how, |face| {
            selection.faces[face as usize]
        })))
    }
}
