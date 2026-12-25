//! Cuts each face in smaller ones and rounds the mesh.

mod smooth;

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};
use smooth::{sharpness, subdivide};

#[derive(Default)]
struct SubdivisionPlugin;

export_plugin!(SubdivisionPlugin);

impl LogicPlugin for SubdivisionPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("subdivision_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Subdivision>(registrar);
    }
}

/// Each level cuts every face in as many squares as it has sides.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "modifier.subdivision")]
pub struct Subdivision {
    pub levels: u32,
    /// Only cuts the faces, and keeps the shape.
    pub is_simple: bool,
}

impl Default for Subdivision {
    fn default() -> Self {
        Self {
            levels: 1,
            is_simple: false,
        }
    }
}

/// More would fill the memory before the user can change their mind.
const MAX_FACES: usize = 10_000_000;

impl Modifier for Subdivision {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let Some(more) = self.levels.checked_sub(1) else {
            return Ok(mesh.clone());
        };
        let faces = mesh.count(Domain::Corner);
        if faces.saturating_mul(4_usize.saturating_pow(more)) > MAX_FACES {
            return Err(ModifierError::new("there would be too many faces"));
        }
        let mut sharp = sharpness(mesh);
        let mut mesh = mesh.clone();
        for _ in 0..self.levels {
            (mesh, sharp) = subdivide(&mesh, &sharp, self.is_simple);
        }
        Ok(mesh)
    }
}
