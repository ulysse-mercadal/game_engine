use engine_api::ecs::{Entity, World};
use engine_api::{Command, CommandError};

/// A change that does not select what it changes: the user draws notes about something else, which
/// stays selected.
pub struct Quiet(pub Box<dyn Command>);

impl Quiet {
    /// Makes a change without selecting anything.
    ///
    /// # Arguments
    ///
    /// * `command` - The change.
    pub fn new(command: impl Command + 'static) -> Self {
        Self(Box::new(command))
    }
}

impl Command for Quiet {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Ok(Box::new(Self(self.0.apply(world)?)))
    }

    fn bytes(&self) -> usize {
        self.0.bytes()
    }

    fn restores(&self) -> Option<Vec<(Entity, &str)>> {
        self.0.restores()
    }

    fn is_done(&self, world: &World) -> bool {
        self.0.is_done(world)
    }
}
