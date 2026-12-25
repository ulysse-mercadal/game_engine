use super::values::{describe, merge};
use super::{has, some_or};
use crate::Editor;
use ai_link::Change;
use editor_api::Request;
use editor_api::ui_kit::tr;
use engine_api::ecs::{ChildOf, Entity, Value, World};
use engine_api::{
    Batch, Command, CommandError, Despawn, Duplicate, EnableComponent, RemoveComponent,
    SetComponent, Spawn, apply_safely,
};
use serde_json::{Map, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Component that gives its name to an object. It belongs to a plugin, that a project can be
/// without.
const NAME: &str = "scene.name";

impl Editor {
    /// The objects of the scene, one on each line, each below its parent. A search
    /// gives a plain list, without what is around.
    ///
    /// # Arguments
    ///
    /// * `search` - A text that their names must have. `None` for all of them.
    pub(super) fn list_objects(&self, search: Option<&str>) -> String {
        let world = self.world();
        let roots = world
            .entities()
            .filter(|it| world.get::<ChildOf>(*it).is_none());
        let mut text = String::new();
        let mut left: Vec<_> = roots.map(|root| (root, 0)).collect();
        left.reverse();
        while let Some((entity, depth)) = left.pop() {
            let name = name_of(world, entity);
            if has(&name, search) {
                let space = "  ".repeat(if search.is_some() { 0 } else { depth });
                let state = if world.is_active(entity) { "" } else { ", off" };
                let components = world.component_ids(entity).join(" ");
                text += &format!("{space}{entity:?} {name:?} [{components}]{state}\n");
            }
            let children = world.sources::<ChildOf>(entity).iter().rev();
            left.extend(children.map(|child| (*child, depth + 1)));
        }
        some_or(text, "no object")
    }

    /// Every component of some objects, with its value.
    ///
    /// # Arguments
    ///
    /// * `objects` - The ids of the objects.
    pub(super) fn read_objects(&self, objects: &[String]) -> Result<String, String> {
        let world = self.world();
        let objects = objects.iter().map(|id| {
            let entity = find(world, &HashMap::new(), id).map_err(|error| error.to_string())?;
            let components = world.component_ids(entity).into_iter().map(|component| {
                let value = world.value(entity, component);
                let value = value.unwrap_or(Ok(Value::Null));
                let value = value.unwrap_or_else(|error| json!({ "cannot be read": error }));
                let is_off = world.is_enabled_by_id(entity, component) == Some(false);
                let name = format!("{component}{}", if is_off { " (off)" } else { "" });
                (name, value)
            });
            Ok((id.clone(), Value::Object(components.collect())))
        });
        let objects = objects.collect::<Result<Map<_, _>, String>>()?;
        Ok(format!("{:#}", Value::Object(objects)))
    }

    /// The components that objects can have, one on each line.
    ///
    /// # Arguments
    ///
    /// * `search` - A text that their ids must have. `None` for all of them.
    pub(super) fn list_components(&self, search: Option<&str>) -> String {
        let components = self.world().component_descriptors();
        let wanted = components.filter(|component| has(component.id, search));
        let lines = wanted.map(|component| format!("{}\n", describe(component)));
        some_or(lines.collect(), "no component")
    }

    /// Selects objects, and no other one.
    ///
    /// # Arguments
    ///
    /// * `objects` - The ids of the objects.
    pub(super) fn select_objects(&mut self, objects: &[String]) -> Result<String, String> {
        let world = self.engine.world();
        let found = objects.iter().map(|id| find(world, &HashMap::new(), id));
        let found = found.collect::<Result<Vec<_>, _>>();
        self.selection
            .select_all(found.map_err(|error| error.to_string())?);
        Ok("done".to_owned())
    }

    /// Makes several changes that the user can undo together. Returns the ids of the
    /// new objects.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads for them.
    /// * `changes` - The changes, in order.
    pub(super) fn change_scene(
        &mut self,
        label: String,
        changes: Vec<Change>,
    ) -> Result<String, String> {
        let created = Arc::default();
        let command = Changes {
            changes,
            created: Arc::clone(&created),
        };
        let request = Request {
            label: format!("{label} ({})", tr("AI")),
            gesture: None,
            command: Box::new(command),
        };
        let result = self.make_change(request);
        let shown = result.map_err(|error| error.to_string())?;
        self.finish_change(Ok(shown));
        let created = created.lock().unwrap_or_else(PoisonError::into_inner);
        let lines = created
            .iter()
            .map(|(key, entity)| format!("{key}: {entity:?}\n"));
        let mut text = format!("done\n{}", lines.collect::<String>());
        if self.game.is_some() {
            text += "The game is started: this will be lost when it stops.\n";
        }
        Ok(text)
    }
}

/// Changes of the scene, that can speak of the objects that those before created.
struct Changes {
    changes: Vec<Change>,
    /// The new objects, with their key or a number, for the answer.
    created: Arc<Mutex<Vec<(String, Entity)>>>,
}

impl Command for Changes {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut keys = HashMap::new();
        let mut created = Vec::new();
        let mut done: Vec<Box<dyn Command>> = Vec::new();
        for (index, change) in self.changes.into_iter().enumerate() {
            let key = match &change {
                Change::Create { key, .. } => Some(key.clone()),
                Change::Duplicate { .. } => Some(None),
                _ => None,
            };
            let command = to_command(world, &keys, change);
            match command.and_then(|command| apply_safely(command, world)) {
                Ok(inverse) => {
                    if let Some(key) = key {
                        let entity = inverse.targets()[0];
                        keys.extend(key.clone().map(|key| (key, entity)));
                        let key = key.unwrap_or_else(|| format!("change {}", index + 1));
                        created.push((key, entity));
                    }
                    done.push(inverse);
                }
                Err(error) => {
                    done.reverse();
                    Box::new(Batch(done)).apply(world)?;
                    let text = format!("change {}: {error}. Nothing was changed.", index + 1);
                    return Err(CommandError::new(text));
                }
            }
        }
        done.reverse();
        *self.created.lock().unwrap_or_else(PoisonError::into_inner) = created;
        Ok(Box::new(Batch(done)))
    }

    /// Those that are already there, for what follows the changes of the user.
    fn targets(&self) -> Vec<Entity> {
        let objects = self.changes.iter().filter_map(|change| match change {
            Change::Create { .. } => None,
            Change::Delete { object }
            | Change::Duplicate { object }
            | Change::Set { object, .. }
            | Change::Remove { object, .. }
            | Change::Enable { object, .. }
            | Change::Move { object, .. } => read_id(object),
        });
        objects.collect()
    }
}

type Keys = HashMap<String, Entity>;

/// What makes a change of an AI.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `keys` - The objects that the changes before it created.
/// * `change` - The change.
fn to_command(
    world: &World,
    keys: &Keys,
    change: Change,
) -> Result<Box<dyn Command>, CommandError> {
    let find = |object: &str| find(world, keys, object);
    let link = |object, parent: &str| {
        Ok::<_, CommandError>(SetComponent::new(object, &ChildOf(find(parent)?)))
    };
    Ok(match change {
        Change::Create {
            key,
            name,
            parent,
            components,
        } => {
            if key.is_some_and(|key| keys.contains_key(&key)) {
                return Err(CommandError::new("another object has the same key"));
            }
            let mut spawn = to_spawn(world, name, components)?;
            if let Some(parent) = parent {
                spawn = spawn.with(&ChildOf(find(&parent)?));
            }
            Box::new(spawn)
        }
        Change::Delete { object } => Box::new(Despawn(find(&object)?)),
        Change::Duplicate { object } => Box::new(Duplicate(vec![find(&object)?])),
        Change::Set {
            object,
            component,
            value,
        } => {
            let entity = find(&object)?;
            let value = new_value(world, entity, &component, value)?;
            Box::new(SetComponent {
                entity,
                component,
                value,
            })
        }
        Change::Remove { object, component } => Box::new(RemoveComponent {
            entity: find(&object)?,
            component,
        }),
        Change::Enable {
            object,
            component,
            enabled,
        } => Box::new(EnableComponent {
            entity: find(&object)?,
            component,
            enabled,
        }),
        Change::Move { object, parent } => {
            let entity = find(&object)?;
            match parent {
                Some(parent) => Box::new(link(entity, &parent)?),
                None if world.get::<ChildOf>(entity).is_none() => Box::new(Batch(Vec::new())),
                None => Box::new(RemoveComponent::new::<ChildOf>(entity)),
            }
        }
    })
}

/// What creates an object. Fields that are missing get their default value.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `name` - The name of the object. `None` to leave it without one.
/// * `components` - What the AI gives for each component, by id.
fn to_spawn(
    world: &World,
    name: Option<String>,
    components: Map<String, Value>,
) -> Result<Spawn, CommandError> {
    let components = components.into_iter().map(|(component, value)| {
        let value = first_value(world, &component, value)?;
        Ok((component, value))
    });
    let mut spawn = Spawn(components.collect::<Result<_, CommandError>>()?);
    if let Some(name) = name {
        spawn.0.push((NAME.to_owned(), name.into()));
    }
    Ok(spawn)
}

/// The value of a component once an AI changed it. What is not given stays as it was, or is as
/// usual if the object does not have the component.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The object.
/// * `component` - The id of the component.
/// * `value` - What the AI gives, which can be nothing.
fn new_value(
    world: &World,
    entity: Entity,
    component: &str,
    value: Value,
) -> Result<Value, CommandError> {
    let info = world.descriptor(component)?.type_info;
    match world.value(entity, component) {
        Some(Ok(old)) if value.is_null() => Ok(old),
        Some(Ok(mut old)) => {
            let merged = merge(Some(info()), &mut old, value);
            merged.map_err(|error| CommandError::new(format!("{component}: {error}")))?;
            Ok(old)
        }
        _ => first_value(world, component, value),
    }
}

/// The value of a component that is added. What is not given is as usual.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `component` - The id of the component.
/// * `value` - What the AI gives, which can be nothing.
fn first_value(world: &World, component: &str, value: Value) -> Result<Value, CommandError> {
    let descriptor = world.descriptor(component)?;
    let default = (descriptor.default_value)();
    let first = match value.is_null() {
        true => default,
        false => {
            let mut first = default.unwrap_or_default();
            merge(Some((descriptor.type_info)()), &mut first, value).map(|()| first)
        }
    };
    first.map_err(|error| CommandError::new(format!("{component}: {error}")))
}

/// The entity of an object.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `keys` - The objects that were just created.
/// * `object` - The id of the entity, or the key of one that was just created.
fn find(world: &World, keys: &Keys, object: &str) -> Result<Entity, CommandError> {
    let known = keys.get(object).copied();
    let entity = known.or_else(|| read_id(object));
    let entity = entity.filter(|entity| world.is_alive(*entity));
    entity.ok_or_else(|| CommandError::new(format!("no object has the id `{object}`")))
}

/// The entity that has this id, which may be gone.
///
/// # Arguments
///
/// * `object` - The id, as an AI reads it.
fn read_id(object: &str) -> Option<Entity> {
    serde_json::from_value(Value::from(object)).ok()
}

/// The name of an object. Empty if it has none.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The object.
fn name_of(world: &World, entity: Entity) -> String {
    let name = world.value(entity, NAME).and_then(Result::ok);
    let name = name.as_ref().and_then(Value::as_str);
    name.unwrap_or_default().to_owned()
}
