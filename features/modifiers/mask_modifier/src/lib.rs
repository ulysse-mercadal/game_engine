//! Only keeps the part of a mesh that is in a group of vertices.

mod cut;

use bevy_reflect::Reflect;
use cut::Cut;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::Kept;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct MaskPlugin;

export_plugin!(MaskPlugin);

impl LogicPlugin for MaskPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("mask_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Mask>(registrar);
    }
}

/// Only keeps the part of a mesh that is in a group of vertices, such as what follows a bone.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "modifier.mask")]
pub struct Mask {
    /// The group of vertices to keep. The one of a bone has its name. Nothing changes if it does not exist.
    pub group: String,
    /// Vertices stay if their weight is above this, from 0 to 1.
    pub threshold: f32,
    /// Removes the group, and keeps the rest.
    pub is_inverted: bool,
    /// Cuts the faces where the weight goes across the threshold, instead of removing them whole.
    pub is_smooth: bool,
}

impl Modifier for Mask {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let weights = mesh.weights();
        let Some(group) = weights.group(&self.group) else {
            return Ok(mesh.clone());
        };
        let vertices = 0..mesh.positions().len() as u32;
        let above: Vec<_> = vertices
            .map(|vertex| match self.is_inverted {
                true => self.threshold - weights.value(vertex, group),
                false => weights.value(vertex, group) - self.threshold,
            })
            .collect();
        match self.is_smooth {
            true => Ok(Cut::new(mesh, &above).finish()),
            false => Ok(self.whole(mesh, &above)),
        }
    }
}

impl Mask {
    /// The edges and the faces that only have vertices that stay.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `above` - How far each vertex is above the threshold.
    fn whole(&self, mesh: &EditMesh, above: &[f32]) -> EditMesh {
        let stays = |vertex: u32| match self.is_inverted {
            true => above[vertex as usize] >= 0.0,
            false => above[vertex as usize] > 0.0,
        };
        let kept = Kept {
            vertices: (0..above.len() as u32).map(stays).collect(),
            edges: mesh
                .edges()
                .iter()
                .map(|ends| ends.iter().all(|end| stays(*end)))
                .collect(),
            faces: mesh
                .faces()
                .map(|face| face.vertices().all(stays))
                .collect(),
        };
        kept.of(mesh)
    }
}
