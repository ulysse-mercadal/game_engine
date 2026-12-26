//! Puts a skin around the edges of a mesh.

mod joint;
mod skeleton;

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, names};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};
use skeleton::Skeleton;

#[derive(Default)]
struct SkinPlugin;

export_plugin!(SkinPlugin);

impl LogicPlugin for SkinPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("skin_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Skin>(registrar);
    }
}

/// Puts a skin around the edges and the vertices of a mesh, as if they were bones. What faces it has are not
/// used. A shape that is the same on both sides gets a skin that is too.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.skin")]
pub struct Skin {
    /// From an edge to its skin, in the space of the mesh. Each vertex can be thicker or thinner than this:
    /// see the `mesh.change_thickness` action.
    pub radius: f32,
    /// How round the skin is where more than two edges meet, from 0 to 1.
    pub branch_smoothing: f32,
    /// Makes the light smooth on the skin.
    pub is_smooth: bool,
}

impl Default for Skin {
    fn default() -> Self {
        Self {
            radius: 0.25,
            branch_smoothing: 0.0,
            is_smooth: false,
        }
    }
}

/// How many corners the skin has for each edge or vertex, at most.
const CORNERS: usize = 96;

impl Modifier for Skin {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        if (mesh.count(Domain::Edge) + mesh.count(Domain::Vertex)) * CORNERS > LARGEST {
            return Err(ModifierError::too_large());
        }
        if !self.radius.is_finite() || !self.branch_smoothing.is_finite() {
            return Err(ModifierError::new("a setting is not a number"));
        }
        let mut skin = Skeleton::new(mesh, self.radius).skin(self.branch_smoothing.clamp(0.0, 1.0));
        let faces = skin.values_mut::<bool>(Domain::Face, names::SMOOTH);
        faces.fill(self.is_smooth);
        Ok(skin)
    }
}
