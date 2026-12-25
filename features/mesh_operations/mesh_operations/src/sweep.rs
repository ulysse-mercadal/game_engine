//! Extrudes the selection several times.

use crate::common::{membership, selected};
use crate::extrude::Extrude;
use crate::merge::merge_with_others;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST};
use engine_api::ecs::Component;
use glam::{Quat, Vec3};
use mesh_tools_types::{Selection, keep_faces};
use modeling_types::{Gesture, Operation, OperationError};
use std::collections::{BTreeSet, HashMap};
use std::f32::consts::{FRAC_PI_2, TAU};

const MOST_STEPS: u32 = 1000;
/// How close the end of a full turn has to be to the start to be linked to it, in meters.
const CLOSE: f32 = 1e-4;

/// Extrudes the selection several times, by the same distance each time.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.extrude_repeat")]
pub struct ExtrudeRepeat {
    /// How many times.
    pub steps: u32,
    /// How far it goes each time, in meters.
    pub offset: Vec3,
}

impl Default for ExtrudeRepeat {
    fn default() -> Self {
        Self {
            steps: 3,
            offset: Vec3::ZERO,
        }
    }
}

impl Operation for ExtrudeRepeat {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let one = Extrude::default().follow(mesh, gesture);
        let steps = self.steps.saturating_add_signed(gesture.scrolled);
        Self {
            steps: steps.clamp(1, MOST_STEPS),
            offset: one.offset,
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        extrude_along(mesh, self.steps, |place| place + self.offset)
    }
}

/// Extrudes the selection several times around an axis.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.spin")]
pub struct Spin {
    /// How many times it is extruded.
    pub steps: u32,
    /// How far it turns in the end, in radians. The end of a full turn is linked to the start.
    pub angle: f32,
    /// The direction that it turns around.
    pub axis: Vec3,
    /// A point of the axis, in the mesh.
    pub center: Vec3,
    /// How far it goes along the axis for each full turn, in meters, as a screw does.
    pub height: f32,
}

impl Default for Spin {
    fn default() -> Self {
        Self {
            steps: 12,
            angle: FRAC_PI_2,
            axis: Vec3::Y,
            center: Vec3::ZERO,
            height: 0.0,
        }
    }
}

impl Operation for Spin {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let axis = self.axis.normalize_or(Vec3::Y);
        let steps = self.steps.clamp(1, MOST_STEPS);
        let step = self.angle / steps as f32;
        let turn = Quat::from_axis_angle(axis, step);
        let climb = axis * self.height * step / TAU;
        let result = extrude_along(mesh, steps, |place| {
            self.center + turn * (place - self.center) + climb
        })?;
        let is_whole = self.height == 0.0 && (self.angle.abs() - TAU).abs() < 1e-4;
        Ok(match is_whole && steps > 2 {
            true => {
                let selection = Selection::of(&result);
                without_inside(&merge_with_others(result, &selection, CLOSE))
            }
            false => result,
        })
    }
}

/// Removes the selected faces that have another one with the same vertices, and this one too: they
/// are inside of what they close.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn without_inside(mesh: &EditMesh) -> EditMesh {
    let around = |face: u32| -> BTreeSet<u32> { mesh.face(face).vertices().collect() };
    let mut same: HashMap<_, Vec<u32>> = HashMap::new();
    for face in Selection::of(mesh).elements(Domain::Face) {
        same.entry(around(face)).or_default();
    }
    for face in 0..mesh.count(Domain::Face) as u32 {
        if let Some(faces) = same.get_mut(&around(face)) {
            faces.push(face);
        }
    }
    let inside = same.into_values().filter(|faces| faces.len() > 1);
    let inside = membership(mesh.count(Domain::Face), inside.flatten());
    keep_faces(mesh, |face| !inside[face as usize])
}

/// Extrudes the selection several times.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `steps` - How many times.
/// * `next` - Gives where a vertex goes at each step, from where it was.
///
/// # Errors
///
/// Fails if nothing is selected, or if there would be too many faces.
fn extrude_along(
    mesh: &EditMesh,
    steps: u32,
    next: impl Fn(Vec3) -> Vec3,
) -> Result<EditMesh, OperationError> {
    let steps = steps.clamp(1, MOST_STEPS);
    let edges = selected(mesh)?.elements(Domain::Edge).count();
    if edges.saturating_mul(steps as usize) > LARGEST {
        return Err(OperationError::too_large());
    }
    let mut result = mesh.clone();
    for _ in 0..steps {
        result = Extrude::default().apply(&result)?;
        let selection = Selection::of(&result);
        let positions = result.positions_mut();
        for vertex in selection.elements(Domain::Vertex) {
            positions[vertex as usize] = next(positions[vertex as usize]);
        }
    }
    Ok(result)
}
