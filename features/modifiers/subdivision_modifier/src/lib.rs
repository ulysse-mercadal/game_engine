//! Cuts each face in smaller ones and rounds the mesh.

use bevy_reflect::Reflect;
use edit_mesh_types::{EditMesh, LARGEST, Relief, Topology};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_levels_types::{Sharpness, face_count, subdivide};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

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
    /// How many times the faces are cut.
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

impl Modifier for Subdivision {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let edges = loose_edges(mesh).saturating_mul(2_usize.saturating_pow(self.levels));
        let faces = face_count(mesh, self.levels);
        if self.levels > 0 && (self.levels > Relief::MOST_LEVELS || edges.max(faces) > LARGEST) {
            return Err(ModifierError::too_large());
        }
        let mut sharp = Sharpness::new(mesh);
        let mut mesh = mesh.clone();
        for _ in 0..self.levels {
            (mesh, sharp) = subdivide(&mesh, &Topology::new(&mesh), &sharp, self.is_simple);
        }
        Ok(mesh)
    }
}

/// How many edges have no face. Each level cuts them in two.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn loose_edges(mesh: &EditMesh) -> usize {
    let mut is_loose = vec![true; mesh.edges().len()];
    for face in mesh.faces() {
        face.edges()
            .for_each(|edge| is_loose[edge as usize] = false);
    }
    is_loose.into_iter().filter(|is_loose| *is_loose).count()
}
