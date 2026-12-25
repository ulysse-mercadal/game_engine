use engine_api::ecs::{Entity, World};
use engine_api::{Command, CommandError};

/// Keeps objects selected, instead of everything that changes with them.
pub struct Quiet(pub Box<dyn Command>, pub Vec<Entity>);

impl Command for Quiet {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self(command, objects) = *self;
        Ok(Box::new(Self(command.apply(world)?, objects)))
    }

    fn targets(&self) -> Vec<Entity> {
        self.1.clone()
    }

    fn bytes(&self) -> usize {
        self.0.bytes()
    }
}
