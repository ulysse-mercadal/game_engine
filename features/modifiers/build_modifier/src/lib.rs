//! Makes a mesh appear one face after the other.

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{Kept, random};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct BuildPlugin;

export_plugin!(BuildPlugin);

impl LogicPlugin for BuildPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("build_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Build>(registrar);
    }
}

/// Makes the faces of a mesh appear one after the other. An animation of `moment` plays it. A mesh
/// without a face shows its edges, or its vertices.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.build")]
pub struct Build {
    /// The time that is shown, in seconds.
    pub moment: f32,
    /// When the first face appears, in seconds.
    pub starts_at: f32,
    /// The time until all the faces are there, in seconds. What has no face only shows in a mesh without any.
    pub duration: f32,
    /// Makes the faces disappear, the last one first.
    pub is_reversed: bool,
    /// Takes the faces in any order, instead of the one of the mesh.
    pub is_random: bool,
    /// Another one gives another random order.
    pub seed: u32,
}

impl Default for Build {
    fn default() -> Self {
        Self {
            moment: 1.0,
            starts_at: 0.0,
            duration: 2.0,
            is_reversed: false,
            is_random: false,
            seed: 0,
        }
    }
}

impl Modifier for Build {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let counts = [Domain::Vertex, Domain::Edge, Domain::Face].map(|it| mesh.count(it));
        let nothing = counts.map(|count| vec![false; count]);
        let [mut vertices, mut edges, mut faces] = nothing;
        let shown = match counts {
            [_, 0, 0] => &mut vertices,
            [_, _, 0] => &mut edges,
            _ => &mut faces,
        };
        let count = (shown.len() as f32 * self.part()).round() as usize;
        for element in self.order(shown.len()).into_iter().take(count) {
            shown[element as usize] = true;
        }
        let kept = Kept {
            vertices,
            edges,
            faces,
        };
        Ok(kept.with_needs(mesh).of(mesh))
    }
}

impl Build {
    /// How much of the mesh is there, from 0 to 1.
    fn part(&self) -> f32 {
        let since = self.moment - self.starts_at;
        let part = match self.duration > 0.0 {
            true => (since / self.duration).clamp(0.0, 1.0),
            false => f32::from(u8::from(since >= 0.0)),
        };
        match self.is_reversed {
            true => 1.0 - part,
            false => part,
        }
    }

    /// The elements, the first one to appear first.
    ///
    /// # Arguments
    ///
    /// * `count` - How many there are.
    fn order(&self, count: usize) -> Vec<u32> {
        let mut order: Vec<_> = (0..count as u32).collect();
        if self.is_random {
            order.sort_by_cached_key(|element| random(*element, self.seed));
        }
        order
    }
}
