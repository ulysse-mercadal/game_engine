use bevy_reflect::Reflect;
use editor_api::ActionError;
use engine_api::ecs::{Component, Entity};
use glam::Affine3A;
use modeling_editor_types::{BindTarget, BoundModifier};

/// The settings of a hook that tell what it follows.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.hook")]
pub struct BoundHook {
    pub object: Option<Entity>,
    /// Where the object was in the mesh.
    pub rest: Option<Affine3A>,
}

impl BoundModifier for BoundHook {
    const BINDS_AT_ONCE: bool = true;
    const TARGET: &'static str = "object";
    const REST: &'static str = "rest";

    fn target(&self) -> Option<Entity> {
        self.object
    }

    fn bind(&mut self, target: &BindTarget) -> Result<(), ActionError> {
        self.rest = Some(target.place(target.entity)?);
        Ok(())
    }

    fn release(&mut self) {
        self.rest = None;
    }

    fn move_rest(&mut self, by: Affine3A) {
        self.rest = self.rest.map(|rest| by * rest);
    }
}
