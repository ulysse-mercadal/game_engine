//! Cuts the faces of a mesh in triangles.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::triangulate_faces;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct TriangulatePlugin;

export_plugin!(TriangulatePlugin);

impl LogicPlugin for TriangulatePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("triangulate_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Triangulate>(registrar);
    }
}

/// Cuts the faces in triangles.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "modifier.triangulate")]
pub struct Triangulate {
    /// Faces with fewer vertices stay.
    pub least_vertices: u32,
}

impl Default for Triangulate {
    fn default() -> Self {
        Self { least_vertices: 4 }
    }
}

impl Modifier for Triangulate {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let is_cut = |face| mesh.face(face).len() >= self.least_vertices as usize;
        Ok(triangulate_faces(mesh, is_cut))
    }
}
