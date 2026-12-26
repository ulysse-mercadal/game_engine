//! Reads the animation of a mesh from a file.

mod recording;

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{Vec3, Vec3Swizzles};
use mesh_tools_types::group_weights;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};
use recording::Recording;

#[derive(Default)]
struct MeshCachePlugin;

export_plugin!(MeshCachePlugin);

impl LogicPlugin for MeshCachePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("mesh_cache_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<MeshCache>(registrar);
    }
}

/// Puts the vertices where another program wrote them, image by image, in a MDD or PC2 file. The mesh needs the
/// same vertices as in this program, in the same order.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.mesh_cache")]
pub struct MeshCache {
    /// The path of the file, from the folder of the project.
    pub file: String,
    /// The image that is shown, from 0 for the first one. Between two images, vertices are between their two
    /// places. It can be animated.
    pub image: f32,
    /// The axis that goes up in the file.
    pub up: Up,
    /// How far vertices go to their place in the file, from 0 to 1.
    pub strength: f32,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is empty or does
    /// not exist.
    pub group: String,
}

/// An axis that goes up.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Up {
    /// As here.
    #[default]
    Y,
    /// As in many modeling programs.
    Z,
}

impl Default for MeshCache {
    fn default() -> Self {
        Self {
            file: String::new(),
            image: 0.0,
            up: Up::default(),
            strength: 1.0,
            group: String::new(),
        }
    }
}

impl Modifier for MeshCache {
    fn files(&self) -> Vec<String> {
        vec![self.file.clone()]
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        if self.file.is_empty() {
            return Err(ModifierError::new("choose a file"));
        }
        let recording = Recording::new(places.file(&self.file)?)?;
        if recording.vertices() != mesh.positions().len() {
            return Err(ModifierError::new(format!(
                "the file is for {} vertices, and the mesh has {}",
                recording.vertices(),
                mesh.positions().len()
            )));
        }
        let weights = group_weights(mesh, &self.group);
        let mut moved = mesh.clone();
        let vertices = moved.positions_mut().iter_mut().zip(weights);
        for (vertex, (position, weight)) in vertices.enumerate() {
            let place = recording.place(self.image, vertex);
            let place = match self.up {
                Up::Y => place,
                Up::Z => place.xzy() * Vec3::new(1.0, 1.0, -1.0),
            };
            *position = position.lerp(place, weight * self.strength);
        }
        Ok(moved)
    }
}
