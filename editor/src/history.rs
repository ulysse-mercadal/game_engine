use editor_api::Request;
use editor_api::egui::Id;
use engine_api::ecs::{Entity, World, catch_panic, drop_safely};
use engine_api::{Batch, Command, CommandError, apply_safely};

/// The oldest changes are forgotten past this many.
const MAX_LENGTH: usize = 1000;
/// The same for the memory that they take, except for the last one.
const MAX_BYTES: usize = 1 << 30;

/// Every change made to the world, to go back and forth.
pub struct History {
    done: Vec<Entry>,
    undone: Vec<Entry>,
    /// The last change can still be extended by the next one.
    is_open: bool,
    /// Number of the last change that was made, and of the one after which the world was
    /// saved. 0 is the state from before every change that is still known.
    last_number: u64,
    saved: Option<u64>,
}

struct Entry {
    number: u64,
    label: String,
    gesture: Option<Id>,
    /// What takes the change back, or makes it again, in reverse order.
    commands: Vec<Box<dyn Command>>,
}

impl Default for History {
    /// The world is saved as it is.
    fn default() -> Self {
        Self {
            done: Vec::new(),
            undone: Vec::new(),
            is_open: false,
            last_number: 0,
            saved: Some(0),
        }
    }
}

impl History {
    /// Whether the world is not as it was saved.
    pub fn is_changed(&self) -> bool {
        self.saved != Some(self.current())
    }

    /// Tells that the world was just saved.
    pub fn mark_saved(&mut self) {
        self.is_open = false;
        self.saved = Some(self.current());
    }

    /// Tells that the world changed in a way that no command knows about.
    pub fn mark_unsaved(&mut self) {
        self.saved = None;
    }

    /// The change that the world is just after.
    fn current(&self) -> u64 {
        self.done.last().map_or(0, |entry| entry.number)
    }

    /// Makes a change. Returns the entities to show.
    pub fn run(
        &mut self,
        world: &mut World,
        request: Request,
    ) -> Result<Vec<Entity>, CommandError> {
        let Request {
            label,
            gesture,
            command,
        } = request;
        let inverse = apply_safely(command, world)?;
        let targets = targets(&*inverse);
        self.undone.drain(..).for_each(drop_safely);
        self.last_number += 1;
        let is_open = std::mem::replace(&mut self.is_open, gesture.is_some());
        match self.done.last_mut() {
            Some(last) if is_open && last.gesture == gesture => last.commands.push(inverse),
            _ => self.done.push(Entry {
                number: self.last_number,
                label,
                gesture,
                commands: vec![inverse],
            }),
        }
        while self.done.len() > MAX_LENGTH || (self.done.len() > 1 && self.bytes() > MAX_BYTES) {
            self.forget_oldest();
        }
        Ok(targets)
    }

    /// Makes a change that is undone with the last one.
    pub fn extend(
        &mut self,
        world: &mut World,
        command: Box<dyn Command>,
    ) -> Result<(), CommandError> {
        let inverse = apply_safely(command, world)?;
        if let Some(last) = self.done.last_mut() {
            last.commands.push(inverse);
        }
        Ok(())
    }

    fn bytes(&self) -> usize {
        let commands = self.done.iter().flat_map(|entry| &entry.commands);
        commands.map(|command| command.bytes()).sum()
    }

    /// Nothing can be added to the last change anymore, see
    /// [`Commands::drag`](editor_api::Commands::drag).
    pub fn end_gesture(&mut self) {
        self.is_open = false;
    }

    pub fn undo(&mut self, world: &mut World) -> Result<Vec<Entity>, CommandError> {
        self.is_open = false;
        let result = play(&mut self.done, &mut self.undone, world);
        self.check_saved(result)
    }

    pub fn redo(&mut self, world: &mut World) -> Result<Vec<Entity>, CommandError> {
        self.is_open = false;
        let result = play(&mut self.undone, &mut self.done, world);
        self.check_saved(result)
    }

    /// A change that failed half-way leaves a world that was never saved.
    fn check_saved<T>(&mut self, result: Result<T, CommandError>) -> Result<T, CommandError> {
        result.inspect_err(|_| self.saved = None)
    }

    /// What is after the oldest change becomes the first known state.
    fn forget_oldest(&mut self) {
        let oldest = self.done.remove(0);
        self.saved = match self.saved {
            Some(0) => None,
            Some(number) if number == oldest.number => Some(0),
            saved => saved,
        };
        drop_safely(oldest);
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
) -> Result<Vec<Entity>, CommandError> {
    let Some(mut entry) = from.pop() else {
        return Ok(Vec::new());
    };
    entry.commands.reverse();
    let inverse = apply_safely(Box::new(Batch(entry.commands)), world)?;
    let targets = targets(&*inverse);
    to.push(Entry {
        number: entry.number,
        label: entry.label,
        gesture: None,
        commands: vec![inverse],
    });
    Ok(targets)
}

/// Commands come from plugins, so this may panic too.
fn targets(command: &dyn Command) -> Vec<Entity> {
    catch_panic(|| command.targets()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::{CommandError, Spawn};

    fn change(history: &mut History, world: &mut World) {
        let request = Request {
            label: String::new(),
            gesture: None,
            command: Box::new(Spawn::default()),
        };
        history.run(world, request).unwrap();
    }

    #[test]
    fn it_knows_when_the_world_is_as_it_was_saved() {
        let (mut history, mut world) = (History::default(), World::new());
        assert!(!history.is_changed());
        change(&mut history, &mut world);
        assert!(history.is_changed());
        history.mark_saved();
        history.undo(&mut world).unwrap();
        assert!(history.is_changed());
        history.redo(&mut world).unwrap();
        assert!(!history.is_changed());
        // The saved state cannot come back after another change.
        history.undo(&mut world).unwrap();
        change(&mut history, &mut world);
        assert!(history.is_changed());
        history.undo(&mut world).unwrap();
        assert!(history.is_changed());
    }

    #[test]
    fn the_saved_state_can_be_forgotten() {
        let (mut history, mut world) = (History::default(), World::new());
        change(&mut history, &mut world);
        history.mark_saved();
        let undo_all = |history: &mut History, world: &mut World| {
            while history.next_undo().is_some() {
                history.undo(world).unwrap();
            }
        };
        for _ in 0..MAX_LENGTH {
            change(&mut history, &mut world);
        }
        undo_all(&mut history, &mut world);
        assert!(!history.is_changed());
        for _ in 0..=MAX_LENGTH {
            change(&mut history, &mut world);
        }
        undo_all(&mut history, &mut world);
        assert!(history.is_changed());
    }

    #[test]
    fn large_changes_are_forgotten_first() {
        struct Large;
        impl Command for Large {
            fn apply(self: Box<Self>, _: &mut World) -> Result<Box<dyn Command>, CommandError> {
                Ok(self)
            }

            fn bytes(&self) -> usize {
                MAX_BYTES / 2
            }
        }
        let (mut history, mut world) = (History::default(), World::new());
        for _ in 0..5 {
            let request = Request {
                label: String::new(),
                gesture: None,
                command: Box::new(Large),
            };
            history.run(&mut world, request).unwrap();
        }
        assert_eq!(history.done.len(), 2);
    }

    #[test]
    fn a_change_that_cannot_be_taken_back_is_not_saved() {
        struct Broken;
        impl Command for Broken {
            fn apply(self: Box<Self>, _: &mut World) -> Result<Box<dyn Command>, CommandError> {
                Err(CommandError::new("it is broken"))
            }
        }
        struct Once;
        impl Command for Once {
            fn apply(self: Box<Self>, _: &mut World) -> Result<Box<dyn Command>, CommandError> {
                Ok(Box::new(Broken))
            }
        }
        let (mut history, mut world) = (History::default(), World::new());
        let request = Request {
            label: String::new(),
            gesture: None,
            command: Box::new(Once),
        };
        history.run(&mut world, request).unwrap();
        assert!(history.undo(&mut world).is_err());
        assert!(history.is_changed());
    }
}
