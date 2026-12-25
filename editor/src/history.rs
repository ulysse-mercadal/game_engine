use editor_api::Request;
use editor_api::egui::Id;
use engine_api::ecs::{Entity, World, catch_panic, drop_safely};
use engine_api::{Batch, Command, CommandError, apply_safely};
use std::collections::HashMap;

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
    /// How many [groups](Group) are not ended yet, one inside the other.
    groups: usize,
    /// Number of the last change that was made, and of the one after which the world was
    /// saved. 0 is the state from before every change that is still known.
    last_number: u64,
    saved: Option<u64>,
}

struct Entry {
    number: u64,
    label: String,
    gesture: Option<Id>,
    way_back: WayBack,
}

/// What takes a change back, or makes it again.
#[derive(Default)]
struct WayBack {
    /// In reverse order.
    commands: Vec<Box<dyn Command>>,
    /// About how much memory they take.
    bytes: usize,
    /// The components that the last commands give a value to, see [`Command::restores`].
    restored: HashMap<Entity, Vec<String>>,
}

impl WayBack {
    /// Adds what takes back the last change. Nothing if those before it do it anyway.
    ///
    /// # Arguments
    ///
    /// * `command` - What takes it back.
    fn push(&mut self, command: Box<dyn Command>) {
        if self.is_known(&*command) {
            return drop_safely(command);
        }
        self.bytes += catch_panic(|| command.bytes()).unwrap_or_default();
        self.commands.push(command);
    }

    /// Whether the commands before this one give a value to all that it does. If not, they will
    /// for the next one.
    ///
    /// # Arguments
    ///
    /// * `command` - What would be added.
    fn is_known(&mut self, command: &dyn Command) -> bool {
        let Some(parts) = catch_panic(|| command.restores()).ok().flatten() else {
            self.restored.clear();
            return false;
        };
        let mut is_known = true;
        for (entity, component) in parts {
            let known = self.restored.entry(entity).or_default();
            if !known.iter().any(|it| it == component) {
                known.push(component.to_owned());
                is_known = false;
            }
        }
        is_known
    }

    /// Whether the world already is as it would leave it.
    ///
    /// # Arguments
    ///
    /// * `world` - What was changed.
    fn is_done(&self, world: &World) -> bool {
        let mut commands = self.commands.iter();
        commands.all(|command| catch_panic(|| command.is_done(world)).unwrap_or_default())
    }
}

impl From<Box<dyn Command>> for WayBack {
    fn from(command: Box<dyn Command>) -> Self {
        let mut way_back = Self::default();
        way_back.push(command);
        way_back
    }
}

/// Changes that will be undone as one, or taken back if one of them fails. See [`History::begin`].
#[must_use]
pub struct Group {
    /// Number of the last change before them.
    before: u64,
    /// What the user could make again.
    undone: Vec<Entry>,
    was_open: bool,
}

impl Default for History {
    /// The world is saved as it is.
    fn default() -> Self {
        Self {
            done: Vec::new(),
            undone: Vec::new(),
            is_open: false,
            groups: 0,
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
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `request` - The change, with what the user reads for it.
    ///
    /// # Errors
    ///
    /// Fails if the change cannot be made.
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
            Some(last) if is_open && last.gesture == gesture => last.way_back.push(inverse),
            _ => self.done.push(Entry {
                number: self.last_number,
                label,
                gesture,
                way_back: inverse.into(),
            }),
        }
        self.trim();
        Ok(targets)
    }

    /// Forgets the oldest changes when there are too many. Not in a group, which may have to be
    /// taken back.
    fn trim(&mut self) {
        if self.groups > 0 {
            return;
        }
        while self.done.len() > MAX_LENGTH || (self.done.len() > 1 && self.bytes() > MAX_BYTES) {
            self.forget_oldest();
        }
    }

    /// Starts to gather the changes that follow, until [`History::end`] or [`History::cancel`].
    pub fn begin(&mut self) -> Group {
        self.groups += 1;
        Group {
            before: self.last_number,
            undone: std::mem::take(&mut self.undone),
            was_open: std::mem::take(&mut self.is_open),
        }
    }

    /// Makes a single change of those of a group.
    ///
    /// # Arguments
    ///
    /// * `group` - What [`History::begin`] gave.
    /// * `label` - What the user reads, or `None` for the label of the first change.
    /// * `gesture` - The one that they are a part of, see
    ///   [`Commands::drag`](editor_api::Commands::drag).
    pub fn end(&mut self, group: Group, label: Option<String>, gesture: Option<Id>) {
        self.groups -= 1;
        let entries = self.take_group(&group);
        let Some((number, first)) = entries.last().map(|it| it.number).zip(entries.first()) else {
            self.undone = group.undone;
            self.is_open = group.was_open;
            return;
        };
        group.undone.into_iter().for_each(drop_safely);
        let label = label.unwrap_or_else(|| first.label.clone());
        let commands = entries
            .into_iter()
            .flat_map(|entry| entry.way_back.commands);
        match self.done.last_mut() {
            Some(last) if group.was_open && gesture.is_some() && last.gesture == gesture => {
                commands.for_each(|command| last.way_back.push(command));
            }
            _ => {
                let mut way_back = WayBack::default();
                commands.for_each(|command| way_back.push(command));
                self.done.push(Entry {
                    number,
                    label,
                    gesture,
                    way_back,
                });
            }
        }
        self.is_open = gesture.is_some();
        self.trim();
    }

    /// Takes back every change of a group, as if it never started.
    ///
    /// # Arguments
    ///
    /// * `group` - What [`History::begin`] gave.
    /// * `world` - What was changed.
    ///
    /// # Errors
    ///
    /// Fails if a change cannot be taken back.
    pub fn cancel(&mut self, group: Group, world: &mut World) -> Result<(), CommandError> {
        self.groups -= 1;
        self.is_open = group.was_open;
        let mut entries = self.take_group(&group);
        let mut gone = Vec::new();
        self.undone = group.undone;
        while !entries.is_empty() {
            let result = play(&mut entries, &mut gone, world);
            self.check_saved(result)?;
        }
        gone.into_iter().for_each(drop_safely);
        Ok(())
    }

    /// Takes the changes of a group out of the history.
    ///
    /// # Arguments
    ///
    /// * `group` - The group.
    fn take_group(&mut self, group: &Group) -> Vec<Entry> {
        let first = self
            .done
            .partition_point(|entry| entry.number <= group.before);
        self.done.split_off(first)
    }

    /// Makes a change that is undone with the last one.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `command` - The change.
    ///
    /// # Errors
    ///
    /// Fails if the change cannot be made.
    pub fn extend(
        &mut self,
        world: &mut World,
        command: Box<dyn Command>,
    ) -> Result<(), CommandError> {
        let inverse = apply_safely(command, world)?;
        if let Some(last) = self.done.last_mut() {
            last.way_back.push(inverse);
        }
        Ok(())
    }

    fn bytes(&self) -> usize {
        self.done.iter().map(|entry| entry.way_back.bytes).sum()
    }

    /// Nothing can be added to the last change anymore, see
    /// [`Commands::drag`](editor_api::Commands::drag). It is forgotten if it changed nothing in
    /// the end.
    ///
    /// # Arguments
    ///
    /// * `world` - What was changed.
    pub fn end_gesture(&mut self, world: &World) {
        let was_open = std::mem::replace(&mut self.is_open, false);
        let last = self.done.last();
        if was_open && last.is_some_and(|entry| entry.way_back.is_done(world)) {
            self.done.pop().into_iter().for_each(drop_safely);
        }
    }

    /// Takes back the last change. Returns the entities to show, none if there is
    /// nothing to undo.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be taken back. It is then lost.
    pub fn undo(&mut self, world: &mut World) -> Result<Vec<Entity>, CommandError> {
        self.is_open = false;
        let result = play(&mut self.done, &mut self.undone, world);
        self.check_saved(result)
    }

    /// Makes again the last change that was undone. Returns the entities to show, none
    /// if there is nothing to redo.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be made again. It is then lost.
    pub fn redo(&mut self, world: &mut World) -> Result<Vec<Entity>, CommandError> {
        self.is_open = false;
        let result = play(&mut self.undone, &mut self.done, world);
        self.check_saved(result)
    }

    /// A change that failed half-way leaves a world that was never saved.
    ///
    /// # Arguments
    ///
    /// * `result` - How the change went.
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

    /// What the user reads for the change that would be made again. `None` if there is
    /// none.
    pub fn next_redo(&self) -> Option<&str> {
        self.undone.last().map(|entry| &*entry.label)
    }
}

/// Plays the last entry of a list, and puts its inverse in another one. An entry that
/// fails is lost: the world changed in a way that no command knows about.
///
/// # Arguments
///
/// * `from` - The list of the entry.
/// * `to` - The list of the inverse.
/// * `world` - The scene.
fn play(
    from: &mut Vec<Entry>,
    to: &mut Vec<Entry>,
    world: &mut World,
) -> Result<Vec<Entity>, CommandError> {
    let Some(entry) = from.pop() else {
        return Ok(Vec::new());
    };
    let mut commands = entry.way_back.commands;
    commands.reverse();
    let inverse = apply_safely(Box::new(Batch(commands)), world)?;
    let targets = targets(&*inverse);
    to.push(Entry {
        number: entry.number,
        label: entry.label,
        gesture: None,
        way_back: inverse.into(),
    });
    Ok(targets)
}

/// Commands come from plugins, so this may panic too.
///
/// # Arguments
///
/// * `command` - The change.
fn targets(command: &dyn Command) -> Vec<Entity> {
    catch_panic(|| command.targets()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::{CommandError, SetComponent, Spawn};
    use glam::Vec3;
    use scene_types::Transform;

    /// Makes a change without a name or a gesture: adds an empty object.
    ///
    /// # Arguments
    ///
    /// * `history` - The history.
    /// * `world` - The scene.
    fn change(history: &mut History, world: &mut World) {
        let request = Request {
            label: String::new(),
            gesture: None,
            command: Box::new(Spawn::default()),
        };
        history.run(world, request).unwrap();
    }

    /// The saved state cannot come back after another change.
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
        history.undo(&mut world).unwrap();
        change(&mut history, &mut world);
        assert!(history.is_changed());
        history.undo(&mut world).unwrap();
        assert!(history.is_changed());
    }

    #[test]
    fn a_group_is_undone_as_one_change() {
        let (mut history, mut world) = (History::default(), World::new());
        change(&mut history, &mut world);
        let group = history.begin();
        change(&mut history, &mut world);
        let inside = history.begin();
        change(&mut history, &mut world);
        history.end(inside, None, None);
        history.end(group, Some("both".to_owned()), None);
        assert_eq!(history.next_undo(), Some("both"));
        assert_eq!(world.entity_count(), 3);
        history.undo(&mut world).unwrap();
        assert_eq!(world.entity_count(), 1);
        history.redo(&mut world).unwrap();
        assert_eq!(world.entity_count(), 3);
    }

    #[test]
    fn a_group_that_is_given_up_leaves_the_rest_as_it_was() {
        let (mut history, mut world) = (History::default(), World::new());
        change(&mut history, &mut world);
        change(&mut history, &mut world);
        history.mark_saved();
        history.undo(&mut world).unwrap();
        let group = history.begin();
        change(&mut history, &mut world);
        change(&mut history, &mut world);
        history.cancel(group, &mut world).unwrap();
        assert_eq!(world.entity_count(), 1);
        history.redo(&mut world).unwrap();
        assert_eq!(world.entity_count(), 2);
        assert!(!history.is_changed());
        let empty = history.begin();
        history.end(empty, None, None);
        assert!(!history.is_changed());
    }

    #[test]
    fn the_groups_of_a_gesture_go_together() {
        let (mut history, mut world) = (History::default(), World::new());
        for _ in 0..3 {
            let group = history.begin();
            change(&mut history, &mut world);
            history.end(group, None, Some(Id::unique("gesture")));
        }
        history.undo(&mut world).unwrap();
        assert_eq!(world.entity_count(), 0);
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

    /// Moves objects to a place along x, as a part of a gesture.
    ///
    /// # Arguments
    ///
    /// * `history` - The history.
    /// * `world` - The scene.
    /// * `objects` - The objects.
    /// * `place` - Where they go.
    fn move_to(history: &mut History, world: &mut World, objects: &[Entity], place: f32) {
        let transform = Transform {
            translation: Vec3::X * place,
            ..Transform::default()
        };
        let places = objects.iter();
        let request = Request {
            label: String::new(),
            gesture: Some(Id::unique("move")),
            command: Box::new(Batch::of(
                places.map(|object| SetComponent::new(*object, &transform)),
            )),
        };
        history.run(world, request).unwrap();
    }

    /// Where objects are along x.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `objects` - The objects.
    fn places(world: &World, objects: &[Entity]) -> Vec<f32> {
        let places = objects.iter();
        places
            .map(|object| world.get::<Transform>(*object).unwrap().translation.x)
            .collect()
    }

    #[test]
    fn a_gesture_keeps_one_way_back_for_each_object() {
        let (mut history, mut world) = (History::default(), World::new());
        let mut spawn = || world.spawn(Transform::default()).unwrap();
        let objects = [spawn(), spawn(), spawn()];
        for place in 1..=50 {
            move_to(&mut history, &mut world, &objects[..2], place as f32);
        }
        for place in 51..=100 {
            move_to(&mut history, &mut world, &objects, place as f32);
        }
        history.end_gesture(&world);
        assert_eq!(history.done[0].way_back.commands.len(), 2);
        history.undo(&mut world).unwrap();
        assert_eq!(places(&world, &objects), [0.0; 3]);
        history.redo(&mut world).unwrap();
        assert_eq!(places(&world, &objects), [100.0; 3]);
        history.undo(&mut world).unwrap();
        assert_eq!(places(&world, &objects), [0.0; 3]);
    }

    #[test]
    fn a_gesture_that_comes_back_is_not_a_change() {
        let (mut history, mut world) = (History::default(), World::new());
        let object = world.spawn(Transform::default()).unwrap();
        history.mark_saved();
        move_to(&mut history, &mut world, &[object], 1.0);
        move_to(&mut history, &mut world, &[object], 0.0);
        assert!(history.is_changed());
        history.end_gesture(&world);
        assert_eq!(history.next_undo(), None);
        assert!(!history.is_changed());
        move_to(&mut history, &mut world, &[object], 1.0);
        history.end_gesture(&world);
        assert_eq!(history.next_undo(), Some(""));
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
