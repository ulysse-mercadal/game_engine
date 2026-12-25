//! Values that go between the engine and Lua.

use engine_api::ecs::Value;
use mlua::{Lua, Value as LuaValue};
use network_types::NetworkError;

/// A table can contain itself.
const DEEPEST: usize = 16;
/// Of the values in a table, and of the bytes of its texts. A small table can hold the same
/// one many times.
const MOST_VALUES: usize = 1 << 16;
const MOST_BYTES: usize = 1 << 20;
/// Above that, a `f64` does not hold every whole number.
const LARGEST_WHOLE: f64 = 9_007_199_254_740_992.0;

pub fn to_lua(lua: &Lua, value: &Value) -> mlua::Result<LuaValue> {
    Ok(match value {
        Value::Null => LuaValue::Nil,
        Value::Bool(value) => LuaValue::Boolean(*value),
        Value::Number(number) => match number.as_i64() {
            Some(whole) => LuaValue::Integer(whole),
            None => LuaValue::Number(number.as_f64().unwrap_or(f64::NAN)),
        },
        Value::String(text) => LuaValue::String(lua.create_string(text)?),
        Value::Array(items) => {
            let table = lua.create_table()?;
            for item in items {
                table.raw_push(to_lua(lua, item)?)?;
            }
            LuaValue::Table(table)
        }
        Value::Object(fields) => {
            let table = lua.create_table()?;
            for (name, value) in fields {
                table.raw_set(name.as_str(), to_lua(lua, value)?)?;
            }
            LuaValue::Table(table)
        }
    })
}

pub fn from_lua(value: &LuaValue) -> Result<Value, NetworkError> {
    let mut budget = Budget {
        values: MOST_VALUES,
        bytes: MOST_BYTES,
    };
    read(value, 0, &mut budget)
}

/// How much more can be read.
struct Budget {
    values: usize,
    bytes: usize,
}

impl Budget {
    fn spend(&mut self, bytes: usize) -> Result<(), NetworkError> {
        let too_large = || NetworkError::new("a value is too large");
        self.values = self.values.checked_sub(1).ok_or_else(too_large)?;
        self.bytes = self.bytes.checked_sub(bytes).ok_or_else(too_large)?;
        Ok(())
    }
}

fn read(value: &LuaValue, depth: usize, budget: &mut Budget) -> Result<Value, NetworkError> {
    if depth > DEEPEST {
        return Err(NetworkError::new("a table is too deep"));
    }
    budget.spend(match value {
        LuaValue::String(text) => text.as_bytes().len(),
        _ => 0,
    })?;
    Ok(match value {
        LuaValue::Nil => Value::Null,
        LuaValue::Boolean(value) => Value::from(*value),
        LuaValue::Integer(number) => Value::from(*number),
        LuaValue::Number(number) if !number.is_finite() => {
            return Err(NetworkError::new("a number is infinite, or not a number"));
        }
        // Lua does not make a difference between 2 and 2.0, but components do.
        LuaValue::Number(number) if number.fract() == 0.0 && number.abs() < LARGEST_WHOLE => {
            Value::from(*number as i64)
        }
        LuaValue::Number(number) => Value::from(*number),
        LuaValue::String(text) => Value::from(text.to_string_lossy()),
        LuaValue::Table(table) if table.raw_len() > 0 => {
            let items = table.sequence_values::<LuaValue>();
            let items = items.map(|item| read(&item.map_err(problem)?, depth + 1, budget));
            Value::Array(items.collect::<Result<_, _>>()?)
        }
        LuaValue::Table(table) => {
            let fields = table.pairs::<String, LuaValue>().map(|field| {
                let (name, value) = field.map_err(problem)?;
                Ok((name, read(&value, depth + 1, budget)?))
            });
            Value::Object(fields.collect::<Result<_, _>>()?)
        }
        other => {
            let kind = other.type_name();
            return Err(NetworkError::new(format!("a {kind} cannot be used here")));
        }
    })
}

/// Without the list of the calls that led there.
pub fn problem(error: mlua::Error) -> NetworkError {
    let text = match &error {
        mlua::Error::CallbackError { cause, traceback } => {
            // The line where the script made the call.
            let lines = traceback.lines().map(str::trim);
            let place = lines
                .filter(|line| !line.starts_with("[C]"))
                .find_map(|line| line.split_once(": in ").map(|(place, _)| place));
            let cause = problem(mlua::Error::clone(cause));
            match place {
                Some(place) if !cause.to_string().starts_with(place) => format!("{place}: {cause}"),
                _ => cause.to_string(),
            }
        }
        mlua::Error::RuntimeError(text) => text.clone(),
        mlua::Error::SyntaxError { message, .. } => message.clone(),
        mlua::Error::ExternalError(cause) => cause.to_string(),
        other => other.to_string(),
    };
    let text = text.split("\nstack traceback:").next().unwrap_or_default();
    NetworkError::new(text)
}
