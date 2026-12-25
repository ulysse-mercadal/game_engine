//! Turns the edges of a mesh into bars.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{Bars, bars};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WireframePlugin;

export_plugin!(WireframePlugin);

impl LogicPlugin for WireframePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("wireframe_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Wireframe>(registrar);
    }
}

/// Bars along the edges of the faces.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.wireframe")]
pub struct Wireframe {
    /// The width of the bars, in meters.
    pub thickness: f32,
    /// Leaves out the faces of the mesh, to see through.
    pub replaces: bool,
}

impl Default for Wireframe {
    fn default() -> Self {
        Self {
            thickness: 0.02,
            replaces: true,
        }
    }
}

/// How many faces a bar has for each corner of the mesh, away from its borders.
const BAR_FACES: usize = 3;

impl Modifier for Wireframe {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        if mesh.count(Domain::Corner) * BAR_FACES > LARGEST {
            return Err(ModifierError::too_large());
        }
        let how = Bars {
            thickness: self.thickness,
            replaces: self.replaces,
        };
        Ok(bars(mesh, how, |_| true))
    }
}
