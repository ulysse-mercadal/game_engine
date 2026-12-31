//! What a script can do to the game, and ask about it.

use crate::numbers::number;
use engine_api::ecs::{Entity, Value};
use engine_api::{Input, Key, LogicRegistrar};
use network_types::{
    GameHost, NetworkError, NetworkPlayer, Parameter, ParameterKind as Kind, ScriptFunction,
    ScriptFunctions,
};
use scene_types::Name;

type Host<'a> = &'a mut dyn GameHost;
type Result<T = Value> = std::result::Result<T, NetworkError>;

struct Function {
    name: &'static str,
    parameters: &'static [Parameter],
    gives_value: bool,
    run: fn(Host, &[Value]) -> Result,
}

impl ScriptFunction for Function {
    fn name(&self) -> &'static str {
        self.name
    }

    fn parameters(&self) -> &'static [Parameter] {
        self.parameters
    }

    fn gives_value(&self) -> bool {
        self.gives_value
    }

    fn call(&self, host: Host, arguments: &[Value]) -> Result {
        (self.run)(host, arguments)
    }
}

/// One thing that a function takes.
///
/// # Arguments
///
/// * `name` - Its name.
/// * `kind` - What it can be.
const fn parameter(name: &'static str, kind: Kind) -> Parameter {
    Parameter { name, kind }
}

const OBJECT: Parameter = parameter("object", Kind::Object);
const COMPONENT: Parameter = parameter("component", Kind::Component);
const FIELD: Parameter = parameter("field", Kind::ComponentField);
const VALUE: Parameter = parameter("value", Kind::Any);
const PLAYER: Parameter = parameter("player", Kind::Player);
const MESSAGE: Parameter = parameter("message", Kind::Message);
const VALUES: Parameter = parameter("values", Kind::MessageValues);
const FROM: Parameter = parameter("from", Kind::Any);
const TO: Parameter = parameter("to", Kind::Any);
const PART: Parameter = parameter("part", Kind::Number);
const NAME: Parameter = parameter("name", Kind::ObjectName);
const KEY: Parameter = parameter("key", Kind::Key);
const NEGATIVE: Parameter = parameter("negative", Kind::Key);
const POSITIVE: Parameter = parameter("positive", Kind::Key);

/// Adds the functions that scripts can call.
///
/// # Arguments
///
/// * `registrar` - Where to add them.
pub fn register(registrar: &mut LogicRegistrar) {
    let mut add = |name, parameters, gives_value, run| {
        registrar.provide::<ScriptFunctions>(Box::new(Function {
            name,
            parameters,
            gives_value,
            run,
        }));
    };
    add("send", &[MESSAGE, VALUES], false, send);
    add("send_to", &[PLAYER, MESSAGE, VALUES], false, send_to);
    add("set", &[OBJECT, COMPONENT, FIELD, VALUE], false, set);
    add("log", &[VALUE], false, log);
    add("get", &[OBJECT, COMPONENT, FIELD], true, get);
    add("object", &[NAME], true, object);
    add("player_object", &[PLAYER], true, player_object);
    add("key", &[KEY], true, key);
    add("axis", &[NEGATIVE, POSITIVE], true, axis);
    add("player", &[], true, |host, _| Ok(host.player().into()));
    add("players", &[], true, |host, _| Ok(host.players().into()));
    add("time", &[], true, |host, _| {
        Ok(host.time().as_secs_f64().into())
    });
    add("delta", &[], true, |host, _| {
        Ok(host.delta().as_secs_f64().into())
    });
    add("ping", &[], true, |host, _| {
        Ok(host.ping().unwrap_or_default().as_secs_f64().into())
    });
    add("mix", &[FROM, TO, PART], true, |_, it| {
        mix(&it[0], &it[1], number(&it[2])?)
    });
    add("distance", &[FROM, TO], true, |_, it| {
        distance(&it[0], &it[1]).map(|it| it.sqrt().into())
    });
}

/// A value as a text. Fails if it is something else.
///
/// # Arguments
///
/// * `value` - The value.
fn text(value: &Value) -> Result<&str> {
    let text = value.as_str();
    text.ok_or_else(|| NetworkError::new(format!("{value} is not a text")))
}

/// A value as the number of a player. Fails if it cannot be one.
///
/// # Arguments
///
/// * `value` - The value.
fn player_number(value: &Value) -> Result<u32> {
    let number = value.as_u64().and_then(|it| it.try_into().ok());
    number.ok_or_else(|| NetworkError::new(format!("{value} is not the number of a player")))
}

/// The entity of an object. Fails if there is no such object.
///
/// # Arguments
///
/// * `host` - The game.
/// * `object` - Its number.
fn entity(host: &dyn GameHost, object: &Value) -> Result<Entity> {
    let entity = object.as_u64().and_then(|number| host.entity(number));
    entity.ok_or_else(|| NetworkError::new(format!("there is no object {object}")))
}

/// Sends a message to everyone, or to the server.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - Name of the message, then its values.
fn send(host: Host, arguments: &[Value]) -> Result {
    host.send(None, text(&arguments[0])?, &arguments[1])?;
    Ok(Value::Null)
}

/// Sends a message to one player.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - Number of the player, name of the message, then its values.
fn send_to(host: Host, arguments: &[Value]) -> Result {
    let player = player_number(&arguments[0])?;
    host.send(Some(player), text(&arguments[1])?, &arguments[2])?;
    Ok(Value::Null)
}

/// Shows a value to who makes the game.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - The value.
fn log(host: Host, arguments: &[Value]) -> Result {
    let value = &arguments[0];
    host.log(
        value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_owned),
    );
    Ok(Value::Null)
}

/// The first object with this name, or nothing.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - The name.
fn object(host: Host, arguments: &[Value]) -> Result {
    let name = text(&arguments[0])?;
    let names = host.world().query::<(Entity, &Name)>();
    let named = names.iter().filter(|(_, it)| it.0 == name);
    let numbers = named.filter_map(|(entity, _)| host.number(entity));
    Ok(numbers.min().into())
}

/// The object of a player, or nothing.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - Number of the player.
fn player_object(host: Host, arguments: &[Value]) -> Result {
    let player = player_number(&arguments[0])?;
    let players = host.world().query::<(Entity, &NetworkPlayer)>();
    let owned = players.iter().filter(|(_, it)| it.number == player);
    let numbers = owned.filter_map(|(entity, _)| host.number(entity));
    Ok(numbers.min().into())
}

/// Whether a key is held. Fails if there is no such key.
///
/// # Arguments
///
/// * `host` - The game.
/// * `name` - Name of the key.
fn is_held(host: &dyn GameHost, name: &Value) -> Result<bool> {
    let name = text(name)?;
    let key = Key::from_name(name);
    let key = key.ok_or_else(|| NetworkError::new(format!("there is no key `{name}`")))?;
    let input = host.world().resource::<Input>();
    Ok(input.is_some_and(|input| input.keys.is_held(key)))
}

/// Whether a key is held.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - Name of the key.
fn key(host: Host, arguments: &[Value]) -> Result {
    is_held(host, &arguments[0]).map(Value::from)
}

/// A direction from two keys: -1, 1, or 0 when none or both are held.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - The key for -1, then the one for 1.
fn axis(host: Host, arguments: &[Value]) -> Result {
    let side = |key| Ok::<_, NetworkError>(i32::from(is_held(host, key)?));
    Ok((side(&arguments[1])? - side(&arguments[0])?).into())
}

/// Reads a part of a component, such as `translation.x`. All of it without a field.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - The object, id of the component, then the field or nothing.
fn get(host: Host, arguments: &[Value]) -> Result {
    let entity = entity(host, &arguments[0])?;
    let id = text(&arguments[1])?;
    let mut component = component(host, entity, id)?;
    Ok(find(&mut component, &arguments[2])?.take())
}

/// Changes a part of a component. Nothing changes if it already has this value. Lua writes an
/// empty list and an empty table in the same way, so a list takes both.
///
/// # Arguments
///
/// * `host` - The game.
/// * `arguments` - The object, id of the component, the field or nothing, then the value.
fn set(host: Host, arguments: &[Value]) -> Result {
    let entity = entity(host, &arguments[0])?;
    let id = text(&arguments[1])?;
    let mut component = component(host, entity, id)?;
    let place = find(&mut component, &arguments[2])?;
    let is_empty = arguments[3].as_object().is_some_and(|it| it.is_empty());
    let value = match place.is_array() && is_empty {
        true => Value::Array(Vec::new()),
        false => arguments[3].clone(),
    };
    if is_same(place, &value) {
        return Ok(Value::Null);
    }
    *place = value;
    let inserted = host.world_mut().insert_value(entity, id, component);
    inserted.map_err(|error| NetworkError::new(error.to_string()))?;
    Ok(Value::Null)
}

/// Whether two values are the same. Lua does not make a difference between 2 and 2.0, so
/// neither does this.
///
/// # Arguments
///
/// * `one` - The first value.
/// * `other` - The second one.
fn is_same(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            a.as_f64() == b.as_f64()
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            let is_there = |(name, a)| b.get(name).is_some_and(|b| is_same(a, b));
            a.len() == b.len() && a.iter().all(is_there)
        }
        _ => one == other,
    }
}

/// A component of an entity, as a value. Fails if there is none.
///
/// # Arguments
///
/// * `host` - The game.
/// * `entity` - The entity.
/// * `id` - Id of the component.
fn component(host: &dyn GameHost, entity: Entity, id: &str) -> Result {
    let value = host.world().value(entity, id);
    let value = value.ok_or_else(|| NetworkError::new(format!("the object has no `{id}`")))?;
    value.map_err(NetworkError::new)
}

/// A part of a component. The numbers of a vector can be named `x`, `y`, `z` and `w`,
/// as everyone does.
///
/// # Arguments
///
/// * `component` - The component.
/// * `path` - Names with dots between them, such as `translation.x`. Null for all of it.
fn find<'a>(component: &'a mut Value, path: &Value) -> Result<&'a mut Value> {
    let mut place = component;
    if path.is_null() {
        return Ok(place);
    }
    for part in text(path)?.split('.').filter(|part| !part.is_empty()) {
        let found = match place {
            Value::Object(fields) => fields.get_mut(part),
            Value::Array(items) => {
                let named = ["x", "y", "z", "w"].iter().position(|name| *name == part);
                let index = named.or_else(|| part.parse().ok());
                index.and_then(|index: usize| items.get_mut(index))
            }
            _ => None,
        };
        let missing = || NetworkError::new(format!("the component has no `{part}`"));
        place = found.ok_or_else(missing)?;
    }
    Ok(place)
}

/// Goes from a value to another, for numbers and lists of numbers.
///
/// # Arguments
///
/// * `from` - The value at 0.
/// * `to` - The value at 1.
/// * `part` - How far to go. It can be less than 0 or more than 1.
fn mix(from: &Value, to: &Value, part: f64) -> Result {
    if let (Value::Array(from), Value::Array(to)) = (from, to) {
        if from.len() != to.len() {
            return Err(NetworkError::new("the lists do not have the same length"));
        }
        let items = from.iter().zip(to).map(|(from, to)| mix(from, to, part));
        return Ok(Value::Array(items.collect::<Result<_>>()?));
    }
    let (from, to) = (number(from)?, number(to)?);
    Ok((from + (to - from) * part).into())
}

/// Square of the distance between two numbers, or between two lists of numbers. If a
/// list is longer, the rest of it is left out.
///
/// # Arguments
///
/// * `from` - The first one.
/// * `to` - The second one.
fn distance(from: &Value, to: &Value) -> Result<f64> {
    if let (Value::Array(from), Value::Array(to)) = (from, to) {
        return from
            .iter()
            .zip(to)
            .map(|(from, to)| distance(from, to))
            .sum();
    }
    Ok((number(to)? - number(from)?).powi(2))
}
