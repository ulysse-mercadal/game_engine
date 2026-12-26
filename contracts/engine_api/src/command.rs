use ecs::{
    Component, EcsError, Entity, Host, SavedComponent, Value, World, catch_panic, drop_safely,
    value_of,
};
use std::collections::HashSet;

/// A change to the world that can be undone. The editor changes nothing without one.
pub trait Command: Send {
    /// Makes the change, and returns the command that takes it back. Nothing must
    /// change on error.
    ///
    /// # Arguments
    ///
    /// * `world` - The world to change.
    ///
    /// # Errors
    ///
    /// Fails if the change is not possible. The world is then as it was.
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError>;

    /// The entities to show once this is done.
    fn targets(&self) -> Vec<Entity> {
        Vec::new()
    }

    /// About how much memory it takes, for one that keeps something large such as pixels. The
    /// oldest changes are forgotten when they take too much.
    fn bytes(&self) -> usize {
        0
    }

    /// The components that it only gives a value to, whatever they were, or `None` if it does
    /// anything else. During a gesture, only the first way back of each one is kept.
    fn restores(&self) -> Option<Vec<(Entity, &str)>> {
        None
    }

    /// Whether the world already is as this would leave it. A gesture that comes back to where it
    /// started is not a change.
    ///
    /// # Arguments
    ///
    /// * `world` - What it would change.
    fn is_done(&self, _world: &World) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct CommandError(String);

impl CommandError {
    /// Makes an error.
    ///
    /// # Arguments
    ///
    /// * `message` - What went wrong, in English and without a capital. The editor translates it.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl From<EcsError> for CommandError {
    fn from(error: EcsError) -> Self {
        Self(error.to_string())
    }
}

/// Applies a command that comes from a plugin. A panic is an error like another.
///
/// # Arguments
///
/// * `command` - The command.
/// * `world` - The world to change.
///
/// # Errors
///
/// Fails if the command does, or if it panics.
pub fn apply_safely(
    command: Box<dyn Command>,
    world: &mut World,
) -> Result<Box<dyn Command>, CommandError> {
    catch_panic(|| command.apply(world)).unwrap_or_else(|panic| Err(CommandError(panic)))
}

/// Several changes made as one, in order. If one fails, those before it are undone, which
/// only fails if a command is wrong.
pub struct Batch(pub Vec<Box<dyn Command>>);

impl Batch {
    /// Makes one change of several, which are undone together.
    ///
    /// # Arguments
    ///
    /// * `changes` - The commands, in order.
    pub fn of<C: Command + 'static>(changes: impl IntoIterator<Item = C>) -> Self {
        let changes = changes.into_iter();
        Self(changes.map(|it| Box::new(it) as Box<dyn Command>).collect())
    }
}

impl Command for Batch {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut done: Vec<Box<dyn Command>> = Vec::with_capacity(self.0.len());
        for command in self.0 {
            match apply_safely(command, world) {
                Ok(inverse) => done.push(inverse),
                Err(error) => {
                    for inverse in done.into_iter().rev() {
                        drop_safely(apply_safely(inverse, world)?);
                    }
                    return Err(error);
                }
            }
        }
        done.reverse();
        Ok(Box::new(Self(done)))
    }

    fn bytes(&self) -> usize {
        self.0.iter().map(|command| command.bytes()).sum()
    }

    fn restores(&self) -> Option<Vec<(Entity, &str)>> {
        let restored: Option<Vec<_>> = self.0.iter().map(|command| command.restores()).collect();
        Some(restored?.concat())
    }

    fn is_done(&self, world: &World) -> bool {
        self.0.iter().all(|command| command.is_done(world))
    }

    fn targets(&self) -> Vec<Entity> {
        let targets = self.0.iter().flat_map(|command| command.targets());
        let mut seen = HashSet::new();
        targets.filter(|target| seen.insert(*target)).collect()
    }
}

/// Creates an entity with these components, by id.
#[derive(Default)]
pub struct Spawn(pub Vec<(String, Value)>);

impl Spawn {
    /// Adds a component to the new entity.
    ///
    /// # Arguments
    ///
    /// * `component` - The component.
    ///
    /// # Panics
    ///
    /// Panics if a value inside the component refuses to be saved.
    pub fn with<T: Component>(mut self, component: &T) -> Self {
        self.0.push((T::ID.to_owned(), saved_value(component)));
        self
    }
}

/// The value of a component, as it is saved. Whether its type can be saved at all is
/// already checked when the component is declared.
///
/// # Arguments
///
/// * `component` - The component.
///
/// # Panics
///
/// Panics if a value inside refuses to be saved.
fn saved_value<T: Component>(component: &T) -> Value {
    let value = value_of(component);
    value.unwrap_or_else(|error| panic!("component `{}` cannot be saved: {error}", T::ID))
}

impl Command for Spawn {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let entity = world.spawn(())?;
        for (component, value) in self.0 {
            if let Err(error) = world.insert_value(entity, &component, value) {
                world.despawn(entity);
                return Err(error.into());
            }
        }
        Ok(Box::new(Despawn(entity)))
    }
}

/// Creates an entity, then makes the changes that need it, such as giving it children.
/// Only the new entity is shown.
pub struct SpawnThen {
    pub spawn: Spawn,
    pub then: Box<dyn FnOnce(Entity) -> Batch + Send>,
}

impl Command for SpawnThen {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self { spawn, then } = *self;
        let despawn = Box::new(spawn).apply(world)?;
        let entity = despawn.targets();
        let changes = catch_panic(|| then(entity[0])).map_err(CommandError);
        let done = changes.and_then(|changes| {
            let others = changes.targets();
            Ok((others, Box::new(changes).apply(world)?))
        });
        match done {
            Ok((others, inverse)) => Ok(Box::new(Shown {
                targets: entity,
                others,
                command: Box::new(Batch(vec![inverse, despawn])),
            })),
            Err(error) => {
                drop_safely(despawn.apply(world)?);
                Err(error)
            }
        }
    }
}

/// Chooses which entities to show, now and once the command is taken back.
struct Shown {
    command: Box<dyn Command>,
    targets: Vec<Entity>,
    others: Vec<Entity>,
}

impl Command for Shown {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Ok(Box::new(Self {
            command: self.command.apply(world)?,
            targets: self.others,
            others: self.targets,
        }))
    }

    fn targets(&self) -> Vec<Entity> {
        self.targets.clone()
    }
}

/// Copies entities with what depends on them, see [`World::copy`].
pub struct Duplicate(pub Vec<Entity>);

impl Command for Duplicate {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Ok(Box::new(DespawnAll(world.copy(&self.0)?)))
    }

    fn targets(&self) -> Vec<Entity> {
        self.0.clone()
    }
}

/// Removes an entity, and those that depend on it such as its children.
pub struct Despawn(pub Entity);

impl Command for Despawn {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        if !world.is_alive(self.0) {
            return Err(EcsError::DeadEntity(self.0).into());
        }
        let respawn = Respawn::prepare(world, self.0)?;
        for entity in &respawn.entities {
            world.keep_handle(*entity);
        }
        world.despawn(self.0);
        Ok(Box::new(respawn))
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.0]
    }
}

/// Removes several entities, even when some depend on others.
pub struct DespawnAll(pub Vec<Entity>);

impl Command for DespawnAll {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let despawn = without_dependents(world, &self.0).into_iter().map(Despawn);
        Box::new(Batch::of(despawn)).apply(world)
    }

    fn targets(&self) -> Vec<Entity> {
        self.0.clone()
    }
}

/// The entities whose removal also removes all the others. When entities depend on each
/// other, one of them is enough.
///
/// # Arguments
///
/// * `world` - The world.
/// * `entities` - The entities to remove.
fn without_dependents(world: &World, entities: &[Entity]) -> Vec<Entity> {
    let mut kept = HashSet::new();
    let mut removed = HashSet::new();
    for entity in entities {
        if !removed.insert(*entity) {
            continue;
        }
        remove_dependents(world, *entity, &mut kept, &mut removed);
        kept.insert(*entity);
    }
    let entities = entities.iter().copied();
    entities.filter(|entity| kept.remove(entity)).collect()
}

/// Notes all that goes with an entity.
///
/// # Arguments
///
/// * `world` - The world.
/// * `entity` - The entity to remove.
/// * `kept` - The entities to remove by name. Those that go with this one leave it.
/// * `removed` - All that is already known to go. What goes with these is known too.
fn remove_dependents(
    world: &World,
    entity: Entity,
    kept: &mut HashSet<Entity>,
    removed: &mut HashSet<Entity>,
) {
    let mut next = vec![entity];
    while let Some(entity) = next.pop() {
        for dependent in world.direct_dependents(entity) {
            match removed.insert(dependent) {
                true => next.push(dependent),
                false => _ = kept.remove(&dependent),
            }
        }
    }
}

/// Puts back entities under the handles they had, so that other commands can still
/// find them.
struct Respawn {
    root: Entity,
    entities: Vec<Entity>,
    components: Vec<SavedPart>,
    /// Relations of other entities, lost when their target died.
    links: Vec<SavedPart>,
}

struct SavedPart {
    entity: Entity,
    component: &'static str,
    saved: SavedComponent,
}

impl Respawn {
    /// Copies an entity and those that depend on it, parents first, with every link
    /// that points to them.
    ///
    /// # Arguments
    ///
    /// * `world` - The world.
    /// * `root` - The entity.
    fn prepare(world: &World, root: Entity) -> Result<Self, CommandError> {
        let mut entities = world.dependents(root);
        entities.push(root);
        entities.reverse();
        let components = entities.iter().flat_map(|entity| {
            let ids = world.component_ids(*entity).into_iter();
            ids.map(|id| (*entity, id))
        });
        let removed: HashSet<_> = entities.iter().copied().collect();
        let links = entities.iter().flat_map(|it| world.relations_to(*it));
        let links = links.filter(|(source, _)| !removed.contains(source));
        Ok(Self {
            root,
            components: save_all(world, components)?,
            links: save_all(world, links)?,
            entities,
        })
    }

    /// Puts back everything that was copied, except the links of entities that are gone
    /// since.
    ///
    /// # Arguments
    ///
    /// * `world` - The world to change.
    fn fill(&self, world: &mut World) -> Result<(), EcsError> {
        for entity in &self.entities {
            world.restore(*entity)?;
        }
        for part in &self.components {
            part.restore(world)?;
        }
        for link in &self.links {
            if world.is_alive(link.entity) {
                link.restore(world)?;
            }
        }
        Ok(())
    }
}

/// Copies components.
///
/// # Arguments
///
/// * `world` - The world.
/// * `parts` - Each component, with its entity.
fn save_all(
    world: &World,
    parts: impl Iterator<Item = (Entity, &'static str)>,
) -> Result<Vec<SavedPart>, CommandError> {
    let saved = parts.filter_map(|(entity, component)| {
        let saved = world.save_component(entity, component)?;
        Some(saved.map(|saved| SavedPart {
            entity,
            component,
            saved,
        }))
    });
    Ok(saved.collect::<Result<_, _>>()?)
}

impl SavedPart {
    /// Puts the component back.
    ///
    /// # Arguments
    ///
    /// * `world` - The world to change.
    fn restore(&self, world: &mut World) -> Result<(), EcsError> {
        world.restore_component(self.entity, self.component, self.saved.clone())
    }
}

/// About how much memory a value takes.
///
/// # Arguments
///
/// * `value` - The value, with all that is inside.
fn bytes_of(value: &Value) -> usize {
    let inside = match value {
        Value::String(text) => text.len(),
        Value::Array(values) => values.iter().map(bytes_of).sum(),
        Value::Object(fields) => {
            let fields = fields.iter();
            fields
                .map(|(name, value)| size_of::<String>() + name.len() + bytes_of(value))
                .sum()
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => 0,
    };
    size_of::<Value>() + inside
}

impl Command for Respawn {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        if let Some(taken) = self.entities.iter().find(|it| world.is_alive(**it)) {
            return Err(EcsError::IndexInUse(*taken).into());
        }
        if let Err(error) = self.fill(world) {
            for entity in &self.entities {
                world.despawn(*entity);
            }
            return Err(error.into());
        }
        Ok(Box::new(Despawn(self.root)))
    }

    fn bytes(&self) -> usize {
        let parts = self.components.iter().chain(&self.links);
        parts.map(|part| bytes_of(&part.saved.value)).sum()
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.root]
    }
}

/// Gives a component to an entity, or replaces the value of the one it has. Fields
/// that are missing get their default value.
pub struct SetComponent {
    pub entity: Entity,
    pub component: String,
    pub value: Value,
}

impl SetComponent {
    /// A command that gives a component to an entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `component` - The component.
    ///
    /// # Panics
    ///
    /// Panics if a value inside the component refuses to be saved.
    pub fn new<T: Component>(entity: Entity, component: &T) -> Self {
        Self {
            entity,
            component: T::ID.to_owned(),
            value: saved_value(component),
        }
    }
}

impl Command for SetComponent {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self {
            entity,
            component,
            value,
        } = *self;
        let old = world.save_component(entity, &component).transpose()?;
        world.insert_value(entity, &component, value)?;
        Ok(match old {
            Some(saved) => Box::new(RestoreComponent {
                entity,
                component,
                saved,
            }),
            None => Box::new(RemoveComponent { entity, component }),
        })
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.entity]
    }
}

pub struct RemoveComponent {
    pub entity: Entity,
    pub component: String,
}

impl RemoveComponent {
    /// A command that removes a component.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn new<T: Component>(entity: Entity) -> Self {
        Self {
            entity,
            component: T::ID.to_owned(),
        }
    }
}

impl Command for RemoveComponent {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self { entity, component } = *self;
        let saved = world.save_component(entity, &component);
        let saved = saved.ok_or_else(|| missing(entity, &component))??;
        world.remove_by_id(entity, &component);
        Ok(Box::new(RestoreComponent {
            entity,
            component,
            saved,
        }))
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.entity]
    }
}

struct RestoreComponent {
    entity: Entity,
    component: String,
    saved: SavedComponent,
}

impl Command for RestoreComponent {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let Self {
            entity,
            component,
            saved,
        } = *self;
        let old = world.save_component(entity, &component).transpose()?;
        world.restore_component(entity, &component, saved)?;
        Ok(match old {
            Some(saved) => Box::new(Self {
                entity,
                component,
                saved,
            }),
            None => Box::new(RemoveComponent { entity, component }),
        })
    }

    fn bytes(&self) -> usize {
        bytes_of(&self.saved.value)
    }

    fn restores(&self) -> Option<Vec<(Entity, &str)>> {
        Some(vec![(self.entity, &self.component)])
    }

    fn is_done(&self, world: &World) -> bool {
        let current = world.save_component(self.entity, &self.component);
        current.is_some_and(|current| current.as_ref() == Ok(&self.saved))
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.entity]
    }
}

/// Hides a component from the systems, or shows it again.
pub struct EnableComponent {
    pub entity: Entity,
    pub component: String,
    pub enabled: bool,
}

impl Command for EnableComponent {
    fn apply(mut self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let old = world.is_enabled_by_id(self.entity, &self.component);
        let old = old.ok_or_else(|| missing(self.entity, &self.component))?;
        world.set_enabled_by_id(self.entity, &self.component, self.enabled);
        self.enabled = old;
        Ok(self)
    }

    fn targets(&self) -> Vec<Entity> {
        vec![self.entity]
    }
}

/// The error of an entity that does not have a component.
///
/// # Arguments
///
/// * `entity` - The entity.
/// * `component` - Id of the component.
fn missing(entity: Entity, component: &str) -> CommandError {
    CommandError(format!("{entity:?} has no component `{component}`"))
}
