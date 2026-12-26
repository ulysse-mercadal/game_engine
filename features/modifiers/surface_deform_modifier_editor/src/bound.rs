use bevy_reflect::Reflect;
use editor_api::ActionError;
use engine_api::ecs::{Component, Entity};
use glam::Vec3;
use modeling_editor_types::{BindTarget, BoundModifier};

/// The settings that tell what the modifier follows.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modifier.surface_deform")]
pub struct BoundSurface {
    pub object: Option<Entity>,
    /// Where its vertices were in the mesh.
    pub rest: Vec<Vec3>,
}

impl BoundModifier for BoundSurface {
    fn target(&self) -> Option<Entity> {
        self.object
    }

    fn is_bound(&self) -> bool {
        !self.rest.is_empty()
    }

    fn bind(&mut self, target: &BindTarget) -> Result<(), ActionError> {
        self.rest = target.vertices()?;
        Ok(())
    }

    fn release(&mut self) {
        self.rest.clear();
    }
}
