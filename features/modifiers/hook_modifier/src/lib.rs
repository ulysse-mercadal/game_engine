//! Makes vertices follow another object.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::{Component, Entity};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Affine3A;
use mesh_tools_types::{Fade, group_weights};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct HookPlugin;

export_plugin!(HookPlugin);

impl LogicPlugin for HookPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("hook_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Hook>(registrar);
    }
}

/// Makes the vertices of a group follow another object from where it was when it was hooked to them.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.hook")]
pub struct Hook {
    /// The object that pulls the vertices. Nothing changes without one.
    pub object: Option<Entity>,
    /// Where the object was in the mesh when it was hooked, or none while it is not. `modifier.bind`
    /// fills it.
    pub rest: Option<Affine3A>,
    /// How far around the object vertices follow it, in the space of the mesh. All of the group does without it.
    pub radius: Option<f32>,
    /// How they follow it less and less.
    pub fade: Fade,
    /// How far they go, from 0 to 1.
    pub strength: f32,
    /// The group of vertices whose weights say how much each one moves. All of them move if it is
    /// empty or does not exist.
    pub group: String,
}

impl Default for Hook {
    fn default() -> Self {
        Self {
            object: None,
            rest: None,
            radius: None,
            fade: Fade::default(),
            strength: 1.0,
            group: String::new(),
        }
    }
}

impl Modifier for Hook {
    fn objects(&self) -> Vec<Entity> {
        self.object.into_iter().collect()
    }

    fn apply(&self, mesh: &EditMesh, places: &Places) -> Result<EditMesh, ModifierError> {
        let mut pulled = mesh.clone();
        let (Some(object), Some(rest)) = (self.object, self.rest) else {
            return Ok(pulled);
        };
        let now = places.get(object);
        let now = now.ok_or_else(|| ModifierError::new("the object is not there anymore"))?;
        let moves = now * rest.inverse();
        if !moves.is_finite() {
            return Err(ModifierError::new("the object was flat when it was hooked"));
        }
        let weights = group_weights(mesh, &self.group);
        for (position, weight) in pulled.positions_mut().iter_mut().zip(weights) {
            let distance = position.distance(rest.translation.into());
            let near = self
                .radius
                .map_or(1.0, |radius| self.fade.at(distance, radius));
            let end = moves.transform_point3(*position);
            *position = position.lerp(end, near * self.strength * weight);
        }
        Ok(pulled)
    }
}
