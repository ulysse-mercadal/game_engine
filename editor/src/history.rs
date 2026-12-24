use editor_api::Request;
use editor_api::egui::Id;
use engine_api::ecs::{Entity, World, catch_panic, drop_safely};
use engine_api::{Batch, Command, CommandError};

/// The oldest changes are forgotten past this many.
const MAX_LENGTH: usize = 1000;

/// Every change made to the world, to go back and forth.
#[derive(Default)]
pub struct History {
    done: Vec<Entry>,
    undone: Vec<Entry>,
    /// The last change can still be extended by the next one.
    is_open: bool,
}

struct Entry {
    label: String,
    gesture: Option<Id>,
    /// What takes the change back, or makes it again, in reverse order.
    commands: Vec<Box<dyn Command>>,
}

impl History {
    /// Makes a change. Returns the entity to show.
    pub fn run(
        &mut self,
        world: &mut World,
        request: Request,
    ) -> Result<Option<Entity>, CommandError> {
        let Request {
            label,
            gesture,
            command,
        } = request;
        let inverse = apply(command, world)?;
        let target = inverse.target();
        self.undone.drain(..).for_each(drop_safely);
        let is_open = std::mem::replace(&mut self.is_open, gesture.is_some());
        match self.done.last_mut() {
            Some(last) if is_open && last.gesture == gesture => last.commands.push(inverse),
            _ => self.done.push(Entry {
                label,
                gesture,
                commands: vec![inverse],
            }),
        }
        if self.done.len() > MAX_LENGTH {
            drop_safely(self.done.remove(0));
        }
        Ok(target)
    }

    /// Nothing can be added to the last change anymore, see
    /// [`Commands::drag`](editor_api::Commands::drag).
    pub fn end_gesture(&mut self) {
        self.is_open = false;
    }

    pub fn undo(&mut self, world: &mut World) -> Result<Option<Entity>, CommandError> {
        self.is_open = false;
        play(&mut self.done, &mut self.undone, world)
    }

    pub fn redo(&mut self, world: &mut World) -> Result<Option<Entity>, CommandError> {
        self.is_open = false;
        play(&mut self.undone, &mut self.done, world)
    }

    /// Name of the change that [`History::undo`] would take back.
    pub fn next_undo(&self) -> Option<&str> {
        self.done.last().map(|entry| &*entry.label)
    }

    pub fn next_redo(&self) -> Option<&str> {
        self.undone.last().map(|entry| &*entry.label)
    }
}

/// Plays the last entry of `from` and puts its inverse in `to`. An entry that fails is
/// lost: the world changed in a way that no command knows about.
fn play(
    from: &mut Vec<Entry>,
    to: &mut Vec<Entry>,
    world: &mut World,
) -> Result<Option<Entity>, CommandError> {
    let Some(mut entry) = from.pop() else {
        return Ok(None);
    };
    entry.commands.reverse();
    let inverse = apply(Box::new(Batch(entry.commands)), world)?;
    let target = inverse.target();
    to.push(Entry {
        label: entry.label,
        gesture: None,
        commands: vec![inverse],
    });
    Ok(target)
}

/// Commands come from plugins.
fn apply(command: Box<dyn Command>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
    catch_panic(|| command.apply(world)).unwrap_or_else(|panic| Err(CommandError::new(panic)))
}
