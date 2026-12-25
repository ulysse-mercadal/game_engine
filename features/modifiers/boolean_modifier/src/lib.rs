//! Adds, removes or keeps the volume of another object.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST};
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
pub use mesh_volumes_types::Volumes;
use mesh_volumes_types::combined;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct BooleanPlugin;

export_plugin!(BooleanPlugin);

impl LogicPlugin for BooleanPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("boolean_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Boolean>(registrar);
    }
}

/// Makes one volume of the mesh and of another one. Both have to be closed. Vertices and edges
/// without a face are left out.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "modifier.boolean")]
pub struct Boolean {
    /// What stays of the two volumes.
    pub operation: Volumes,
    /// The object with the other volume. Nothing changes without one.
    pub object: Option<Entity>,
}

impl Modifier for Boolean {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn meshes(&self) -> Vec<Entity> {
        self.objects()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let Some(object) = self.object else {
            return Ok(mesh.clone());
        };
        let (Some(other), Some(place)) = (places.mesh(object), places.get(object)) else {
            let message = "the other object has no mesh that can be used";
            return Err(ModifierError::new(message));
        };
        let elements = mesh.count(Domain::Corner) + other.count(Domain::Corner);
        if elements > LARGEST {
            return Err(ModifierError::too_large());
        }
        let both = mesh.joined(other, place);
        let first = mesh.count(Domain::Face) as u32;
        let result = combined(&both, first, self.operation);
        result.map_err(|error| ModifierError::new(error.to_string()))
    }
}
