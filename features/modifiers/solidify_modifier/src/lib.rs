//! Gives a thickness to a surface.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{Shell, shell};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct SolidifyPlugin;

export_plugin!(SolidifyPlugin);

impl LogicPlugin for SolidifyPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("solidify_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Solidify>(registrar);
    }
}

/// A second surface behind the first one, linked to it along the borders.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.solidify")]
pub struct Solidify {
    /// From one surface to the other, in meters.
    pub thickness: f32,
    /// -1 grows on the inside, 1 on the outside, and 0 on both.
    pub offset: f32,
    /// Closes the space between the two surfaces along the borders.
    pub fills_rim: bool,
}

impl Default for Solidify {
    fn default() -> Self {
        Self {
            thickness: 0.01,
            offset: -1.0,
            fills_rim: true,
        }
    }
}

impl Modifier for Solidify {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        if mesh.count(Domain::Face) * 2 > LARGEST {
            return Err(ModifierError::too_large());
        }
        let how = Shell {
            thickness: self.thickness,
            offset: self.offset,
            fills_rim: self.fills_rim,
        };
        Ok(shell(mesh, how, |_| true))
    }
}
