//! Pulls a part of a mesh from an object to another.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{Fade, group_weights};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WarpPlugin;

export_plugin!(WarpPlugin);

impl LogicPlugin for WarpPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("warp_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Warp>(registrar);
    }
}

/// Pulls the vertices around an object along to where another object is, with its turn and its size.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.warp")]
pub struct Warp {
    /// The object around which the vertices are taken.
    pub from: Option<Entity>,
    /// The object that they go to. Nothing changes without both.
    pub to: Option<Entity>,
    /// How far around the first object vertices move, in the space of the mesh.
    pub radius: f32,
    /// How they move less and less away from it.
    pub fade: Fade,
    /// How far they go, from 0 to 1.
    pub strength: f32,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
}

impl Default for Warp {
    fn default() -> Self {
        Self {
            from: None,
            to: None,
            radius: 1.0,
            fade: Fade::default(),
            strength: 1.0,
            group: String::new(),
        }
    }
}

impl Modifier for Warp {
    fn objects(&self) -> Vec<Entity> {
        self.from.into_iter().chain(self.to).collect()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let mut warped = mesh.clone();
        let (Some(from), Some(to)) = (self.from, self.to) else {
            return Ok(warped);
        };
        let (Some(from), Some(to)) = (places.get(from), places.get(to)) else {
            return Err(ModifierError::new(
                "one of the objects is not there anymore",
            ));
        };
        let moves = to * from.inverse();
        if !moves.is_finite() {
            return Err(ModifierError::new("the object to start from is flat"));
        }
        let weights = group_weights(mesh, &self.group);
        for (position, weight) in warped.positions_mut().iter_mut().zip(weights) {
            let distance = position.distance(from.translation.into());
            let strength = self.fade.at(distance, self.radius) * self.strength * weight;
            *position = position.lerp(moves.transform_point3(*position), strength);
        }
        Ok(warped)
    }
}
