//! Makes a mesh softer without adding vertices.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::smooth;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct SmoothPlugin;

export_plugin!(SmoothPlugin);

impl LogicPlugin for SmoothPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("smooth_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Smooth>(registrar);
    }
}

/// Moves each vertex towards the middle of its neighbors.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.smooth")]
pub struct Smooth {
    /// How far they go: 0 does nothing, 1 goes all the way.
    pub factor: f32,
    /// How many times it is done.
    pub repeat: u32,
}

impl Default for Smooth {
    fn default() -> Self {
        Self {
            factor: 0.5,
            repeat: 1,
        }
    }
}

impl Modifier for Smooth {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let mut mesh = mesh.clone();
        smooth(&mut mesh, |_| self.factor, self.repeat.min(1000));
        Ok(mesh)
    }
}
