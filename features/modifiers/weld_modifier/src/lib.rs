//! Merges the vertices of a mesh that are at the same place.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::weld;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WeldPlugin;

export_plugin!(WeldPlugin);

impl LogicPlugin for WeldPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("weld_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Weld>(registrar);
    }
}

/// Vertices closer than a distance become one.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.weld")]
pub struct Weld {
    /// How close they have to be, in meters.
    pub distance: f32,
}

impl Default for Weld {
    fn default() -> Self {
        Self { distance: 0.001 }
    }
}

impl Modifier for Weld {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        Ok(weld(mesh, self.distance.max(0.0), |_| true))
    }
}
