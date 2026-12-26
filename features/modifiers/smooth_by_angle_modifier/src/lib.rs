//! Shows an edge where a smooth mesh turns enough.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::sharp_edges;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};
use std::f32::consts::PI;

#[derive(Default)]
struct SmoothByAnglePlugin;

export_plugin!(SmoothByAnglePlugin);

impl LogicPlugin for SmoothByAnglePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("smooth_by_angle_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<SmoothByAngle>(registrar);
    }
}

/// Marks the edges where the surface turns as sharp, for light to go smoothly over the other ones only. The marks
/// follow the shape. The edges that the user marked stay sharp, and flat faces stay flat.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.smooth_by_angle")]
pub struct SmoothByAngle {
    /// How much the surface turns at the first edges that are sharp, in radians.
    pub angle: f32,
}

impl Default for SmoothByAngle {
    fn default() -> Self {
        Self { angle: PI / 6.0 }
    }
}

impl Modifier for SmoothByAngle {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let turns = sharp_edges(mesh, self.angle);
        let mut smoothed = mesh.clone();
        if turns.contains(&true) {
            smoothed.keep_normals(|smoothed| {
                let marks = smoothed.values_mut::<bool>(Domain::Edge, names::SHARP);
                let edges = marks.iter_mut().zip(turns);
                edges.for_each(|(is_sharp, turns)| *is_sharp |= turns);
            });
        }
        Ok(smoothed)
    }
}
