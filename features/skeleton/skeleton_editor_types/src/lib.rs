//! What the plugins of the editor that work with bones share.

use editor_api::WorldView;
use engine_api::ecs::{ChildOf, Entity};
use skeleton_types::{Bone, Links};

/// To find bones in the scene that the editor shows.
pub struct SceneLinks<'a>(pub WorldView<'a>);

impl Links for SceneLinks<'_> {
    fn parent(&self, entity: Entity) -> Option<Entity> {
        self.0.get::<ChildOf>(entity).map(|link| link.0)
    }

    fn children(&self, entity: Entity) -> &[Entity] {
        self.0.sources::<ChildOf>(entity)
    }

    fn bone<R>(&self, entity: Entity, read: impl FnOnce(&str) -> R) -> Option<R> {
        self.0.get::<Bone>(entity).map(|bone| read(&bone.name))
    }
}
