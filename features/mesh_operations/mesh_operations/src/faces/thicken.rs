use crate::common::{agreeing_with_faces, selected_faces};
use crate::faces::turned;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST};
use engine_api::ecs::Component;
use mesh_tools_types::{Bars, Selection, Shell, bars, shell};
use modeling_types::{Gesture, Operation, OperationError};

/// Gives a thickness to the selected faces: a second surface goes behind them, and is linked to
/// their border.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.solidify")]
pub struct SolidifyFaces {
    /// From one surface to the other, in meters. Below 0, the second one goes in front.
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
        if corners(mesh, &selection) * 2 > LARGEST {
            return Err(OperationError::too_large());
        }
        let turned = match self.thickness < 0.0 {
            true => Some(turned(mesh, &selection.faces)),
            false => None,
        };
        let mesh = turned.as_ref().unwrap_or(mesh);
        let how = Shell {
            thickness: self.thickness.abs(),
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
        if corners(mesh, &selection) * 4 > LARGEST {
            return Err(OperationError::too_large());
        }
        let how = Bars {
            thickness: self.thickness,
            replaces: self.replaces,
        };
        Ok(agreeing_with_faces(bars(mesh, how, |face| {
            selection.faces[face as usize]
        })))
    }
}

/// How many corners the selected faces have.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
fn corners(mesh: &EditMesh, selection: &Selection) -> usize {
    let faces = selection.elements(Domain::Face);
    faces.map(|face| mesh.face(face).len()).sum()
}
