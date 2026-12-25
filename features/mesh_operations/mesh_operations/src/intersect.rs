//! Cuts the selected faces and the others where they go through each other.

mod crossings;

use crate::common::{agreeing_with_faces, selected_faces};
use crate::drawing::Drawing;
use bevy_reflect::Reflect;
use crossings::Crossings;
use edit_mesh_types::{Domain, EditMesh, LARGEST, Topology, newell_normal};
use engine_api::ecs::Component;
use glam::Affine3A;
use mesh_tools_types::{Selection, angle_between, keep_faces, triangulate_faces};
use mesh_volumes_types::{Volumes, combined};
use modeling_types::{Operation, OperationError};

/// How much a face can bend and still be seen as flat, in radians.
const FLAT: f32 = 1e-3;

/// Cuts the selected faces and the others where they go through each other. The surfaces stay apart.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.intersect")]
pub struct Intersect;

impl Operation for Intersect {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        let crossings = Crossings::new(mesh, &topology, &selection);
        let is_bent = |face: u32| crossings.has(face) && !is_flat(mesh, face);
        let flat = triangulate_faces(mesh, is_bent);
        let topology = Topology::new(&flat);
        let selection = Selection::of(&flat);
        let crossings = Crossings::new(&flat, &topology, &selection);
        let mut drawing = Drawing::new(&flat, &topology);
        crossings.draw(&mut drawing);
        let drawn = drawing.finish();
        match drawn.lines.is_empty() {
            true => Err(OperationError::new(
                "the selected faces go through no other one",
            )),
            false => Ok(drawn.with_lines()),
        }
    }
}

/// Whether all the triangles of a face look to the same side.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
fn is_flat(mesh: &EditMesh, face: u32) -> bool {
    let vertices: Vec<_> = mesh.face(face).vertices().collect();
    let normal = mesh.face_normal(face);
    let mut triangles = mesh.face_triangles(face).into_iter();
    triangles.all(|sides| {
        let points = sides.map(|side| mesh.position(vertices[side]));
        angle_between(newell_normal(points.into_iter()), normal) < FLAT
    })
}

/// Makes one volume of the selected faces and of the others. Both have to be closed.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.boolean")]
pub struct CombineVolumes {
    /// What stays of the two volumes: the first one is around the faces that are not selected.
    pub operation: Volumes,
    /// Takes the volume of the selected faces as the first one.
    pub swaps: bool,
}

impl Operation for CombineVolumes {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        if mesh.count(Domain::Corner) > LARGEST {
            return Err(OperationError::too_large());
        }
        let is_selected = |face: u32| selection.faces[face as usize];
        let first = keep_faces(mesh, |face| is_selected(face) == self.swaps);
        let second = keep_faces(mesh, |face| is_selected(face) != self.swaps);
        let count = first.count(Domain::Face) as u32;
        if count == 0 || second.count(Domain::Face) == 0 {
            return Err(OperationError::new("select one volume and not the other"));
        }
        let both = first.joined(&second, Affine3A::IDENTITY);
        let result = combined(&both, count, self.operation);
        let result = result.map_err(|error| OperationError::new(error.to_string()))?;
        let alone = keep_faces(mesh, |_| false);
        Ok(agreeing_with_faces(match alone.count(Domain::Vertex) {
            0 => result,
            _ => result.joined(&alone, Affine3A::IDENTITY),
        }))
    }
}
