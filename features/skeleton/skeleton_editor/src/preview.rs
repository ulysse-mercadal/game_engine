//! Puts bones back where they really are before the scene is saved.

use editor_api::{Previewer, WorldView};
use engine_api::ecs::{Entity, World};
use engine_api::{Command, CommandError};
use scene_types::{Previewed, Transform};

pub struct ClipPreviews;

impl Previewer for ClipPreviews {
    fn take_back(&self, world: WorldView) -> Vec<Box<dyn Command>> {
        let previewed = world.query::<(Entity, &Previewed)>();
        let entities = previewed.iter().map(|(entity, _)| entity);
        let commands = entities.map(|entity| Box::new(TakeBack(entity)) as Box<dyn Command>);
        commands.collect()
    }
}

struct TakeBack(Entity);

impl Command for TakeBack {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let entity = self.0;
        let gone = || CommandError::new("the bone is gone");
        let place = *world.get::<Transform>(entity).ok_or_else(gone)?;
        let previewed = *world.get::<Previewed>(entity).ok_or_else(gone)?;
        Previewed::take_back(world, entity);
        Ok(Box::new(ShowAgain(entity, place, previewed)))
    }
}

struct ShowAgain(Entity, Transform, Previewed);

impl Command for ShowAgain {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self(entity, place, previewed) = *self;
        let failed = |error: engine_api::ecs::EcsError| CommandError::new(error.to_string());
        world.insert(entity, place).map_err(failed)?;
        world.insert(entity, previewed).map_err(failed)?;
        Ok(Box::new(TakeBack(entity)))
    }
}
