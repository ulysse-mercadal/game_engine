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

/// Turns a value into one of Lua.
///
/// # Arguments
///
/// * `lua` - The state of Lua.
/// * `value` - The value.
///
/// # Errors
///
/// Fails if there is no memory left for the script.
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

/// Turns a value of Lua into one that components and messages understand.
///
/// # Arguments
///
/// * `value` - The value.
///
/// # Errors
///
/// Fails if it is a function or another thing that only Lua has, a number that is not
/// finite, a text that is too large, or a table that is too large, too deep, has a
/// key that cannot be a text, or is a list with names or holes.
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
    /// Counts a value.
    ///
    /// # Arguments
    ///
    /// * `bytes` - Size of its text, or 0.
    fn spend(&mut self, bytes: usize) -> Result<(), NetworkError> {
        let too_large = || NetworkError::new("a value is too large");
        self.values = self.values.checked_sub(1).ok_or_else(too_large)?;
        self.bytes = self.bytes.checked_sub(bytes).ok_or_else(too_large)?;
        Ok(())
    }
}

/// Reads a value, and those inside it. Lua does not make a difference between 2 and
/// 2.0, but components do: a number without decimals becomes a whole one.
///
/// # Arguments
///
/// * `value` - The value.
/// * `depth` - How many tables it is in.
/// * `budget` - How much can still be read.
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
        LuaValue::Number(number) if number.fract() == 0.0 && number.abs() < LARGEST_WHOLE => {
            Value::from(*number as i64)
        }
        LuaValue::Number(number) => Value::from(*number),
        LuaValue::String(text) => Value::from(text.to_string_lossy()),
        LuaValue::Table(table) if table.raw_len() > 0 => {
            let items = table.sequence_values::<LuaValue>();
            let items = items.map(|item| read(&item.map_err(problem)?, depth + 1, budget));
            let items = items.collect::<Result<Vec<_>, _>>()?;
            let mut pairs = table.pairs::<LuaValue, LuaValue>();
            if pairs.nth(items.len()).is_some() {
                let text = "a table mixes a list and names, or its list has a hole";
                return Err(NetworkError::new(text));
            }
            Value::Array(items)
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

/// The message of an error, without the list of the calls that led there, but with the
/// line where the script made the call.
///
/// # Arguments
///
/// * `error` - The error.
pub fn problem(error: mlua::Error) -> NetworkError {
    let text = match &error {
        mlua::Error::CallbackError { cause, traceback } => {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads what a piece of Lua gives.
    ///
    /// # Arguments
    ///
    /// * `text` - The piece of Lua.
    fn value_of(text: &str) -> Result<Value, String> {
        let lua = Lua::new();
        let value = lua.load(text).eval::<LuaValue>().unwrap();
        from_lua(&value).map_err(|error| error.to_string())
    }

    #[test]
    fn a_table_is_a_list_or_has_names() {
        let list = Value::from(vec![1, 2]);
        assert_eq!(value_of("return { 1, 2 }"), Ok(list.clone()));
        let named = Value::Object([("a".to_owned(), list)].into_iter().collect());
        assert_eq!(value_of("return { a = { 1, 2 } }"), Ok(named));
        assert_eq!(value_of("return {}"), Ok(Value::Object(Default::default())));
    }

    #[test]
    fn nothing_in_a_table_is_lost() {
        for text in [
            "return { 1, 2, name = 'a' }",
            "return { 1, nil, 3 }",
            "return { nil, 2 }",
            "local t = { 1 } t[3] = 3 return t",
        ] {
            let value = value_of(text);
            assert!(value.is_err(), "{text} → {value:?}");
        }
    }
}
