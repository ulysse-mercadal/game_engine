//! Runs the Lua file that declares a protocol, and tells what to do with it.

use crate::host::Host;
use crate::values::{from_lua, problem, to_lua};
use engine_api::ecs::Value;
use engine_api::{Extensions, SharedExtension};
use mlua::{
    Function, HookTriggers, Lua, LuaOptions, StdLib, Table, Value as LuaValue, Variadic, VmState,
};
use network_types::{
    Field, Message, Moment, NetworkError, ParameterKind, Protocol, ScriptFunction, ScriptFunctions,
    Sender, Side,
};
use std::collections::BTreeMap;

pub struct Script {
    lua: Lua,
    handlers: Vec<Handler>,
}

struct Handler {
    moment: Moment,
    /// The side or the message that it is for.
    choice: Option<String>,
    run: Function,
}

/// What the file declares while it is read.
#[derive(Default)]
struct Declared {
    protocol: Protocol,
    handlers: Vec<Handler>,
}

/// How many instructions the script ran since the engine called it.
#[derive(Default)]
struct Spent(u64);

/// A script that goes on for longer than that would freeze the game.
const MOST_INSTRUCTIONS: u64 = 10_000_000;
const CHECK_PERIOD: u32 = 10_000;
const MOST_MEMORY: usize = 256 << 20;
/// They read files, or would let a script go on after it was told to stop.
const REMOVED: [&str; 6] = [
    "dofile",
    "load",
    "loadfile",
    "pcall",
    "xpcall",
    "collectgarbage",
];

impl Script {
    /// Reads a script, and what it declares. Only text is accepted, because the binary
    /// form of Lua could do anything.
    ///
    /// # Arguments
    ///
    /// * `name` - Path of the file, for errors.
    /// * `text` - What is in the file.
    /// * `extensions` - Where the functions of the plugins are.
    ///
    /// # Errors
    ///
    /// Fails if the script has a mistake, or waits for something that does not exist.
    pub fn load(
        name: &str,
        text: &str,
        extensions: &Extensions,
    ) -> Result<(Self, Protocol), NetworkError> {
        let lua = create_lua(extensions).map_err(problem)?;
        lua.set_app_data(Declared::default());
        let chunk = lua.load(text).set_name(format!("@{name}"));
        let result = chunk.set_mode(mlua::chunk::ChunkMode::Text).exec();
        let declared = lua.remove_app_data::<Declared>().unwrap_or_default();
        result.map_err(problem)?;
        let Declared { protocol, handlers } = declared;
        check_handlers(&protocol, &handlers)?;
        Ok((Self { lua, handlers }, protocol))
    }

    /// Lets the functions of the script use the game, until [`Self::leave`].
    ///
    /// # Arguments
    ///
    /// * `host` - The game.
    pub fn enter(&self, host: Host) {
        self.lua.set_app_data(host);
    }

    /// Takes the game back. `None` if it was not there.
    pub fn leave(&self) -> Option<Host> {
        self.lua.remove_app_data()
    }

    /// Changes the game that the functions of the script use. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `change` - What to do with it.
    pub fn host<R>(&self, change: impl FnOnce(&mut Host) -> R) -> Option<R> {
        self.lua
            .app_data_mut::<Host>()
            .map(|mut host| change(&mut host))
    }

    /// Calls what the script gave for a moment, and returns the errors. One that fails
    /// does not stop the others.
    ///
    /// # Arguments
    ///
    /// * `moment` - When it happens.
    /// * `choice` - The side or the message that the function was declared for, if the moment has one.
    /// * `given` - What to give to the function.
    pub fn run(&self, moment: Moment, choice: Option<&str>, given: &[Value]) -> Vec<NetworkError> {
        let is_for = |it: &&Handler| it.moment == moment && it.choice.as_deref() == choice;
        let mut problems = Vec::new();
        for handler in self.handlers.iter().filter(is_for) {
            self.lua.set_app_data(Spent::default());
            let given = given.iter().map(|value| to_lua(&self.lua, value));
            let given = given.collect::<mlua::Result<Variadic<_>>>();
            let result = given.and_then(|given| handler.run.call::<()>(given));
            problems.extend(result.err().map(problem));
        }
        problems
    }
}

/// A state of Lua with nothing that reaches the disk or the system. A script that takes
/// too much memory or too long fails.
///
/// # Arguments
///
/// * `extensions` - Where the functions of the plugins are.
fn create_lua(extensions: &Extensions) -> mlua::Result<Lua> {
    let libraries = StdLib::MATH | StdLib::STRING | StdLib::TABLE | StdLib::UTF8;
    let lua = Lua::new_with(libraries, LuaOptions::default())?;
    lua.set_memory_limit(MOST_MEMORY)?;
    let globals = lua.globals();
    for name in REMOVED {
        globals.raw_remove(name)?;
    }
    globals.raw_set("setmetatable", safe_setmetatable(&lua, &globals)?)?;
    lua.set_app_data(Spent::default());
    let period = HookTriggers::new().every_nth_instruction(CHECK_PERIOD);
    lua.set_hook(period, |lua, place| {
        let spent = lua.app_data_mut::<Spent>().map(|mut spent| {
            spent.0 += u64::from(CHECK_PERIOD);
            spent.0
        });
        match spent.unwrap_or(0) > MOST_INSTRUCTIONS {
            true => {
                let source = place.source().short_src.unwrap_or_default().into_owned();
                let line = place.current_line().unwrap_or(0);
                let text = format!("{source}:{line}: the script never ends");
                Err(mlua::Error::runtime(text))
            }
            false => Ok(VmState::Continue),
        }
    })?;
    add_declarations(&lua, &globals)?;
    for function in extensions.get::<ScriptFunctions>() {
        if let Some(name) = function.call(|it| it.name()) {
            globals.raw_set(name, wrap(&lua, name, function.share())?)?;
        }
    }
    Ok(lua)
}

/// A `setmetatable` that refuses finalizers: nothing can stop one that never ends.
///
/// # Arguments
///
/// * `lua` - The state of Lua.
/// * `globals` - What every script can use.
fn safe_setmetatable(lua: &Lua, globals: &Table) -> mlua::Result<Function> {
    let set: Function = globals.raw_get("setmetatable")?;
    lua.create_function(move |_, (table, meta): (LuaValue, LuaValue)| {
        if let LuaValue::Table(meta) = &meta
            && meta.raw_get::<LuaValue>("__gc")? != LuaValue::Nil
        {
            return Err(mlua::Error::runtime("`__gc` cannot be used here"));
        }
        set.call::<LuaValue>((table, meta))
    })
}

/// A function of a plugin, as Lua calls it.
///
/// # Arguments
///
/// * `lua` - The state of Lua.
/// * `name` - Name in scripts.
/// * `function` - The function.
fn wrap(
    lua: &Lua,
    name: &'static str,
    function: SharedExtension<dyn ScriptFunction>,
) -> mlua::Result<Function> {
    let count = function.call(|it| it.parameters().len()).unwrap_or(0);
    lua.create_function(move |lua, given: Variadic<LuaValue>| {
        let fail = |error: NetworkError| mlua::Error::runtime(format!("{name}: {error}"));
        if given.len() > count {
            let text = format!("{name}: it takes {count} values, not {}", given.len());
            return Err(mlua::Error::runtime(text));
        }
        let values = given.iter().map(|it| from_lua(it).map_err(fail));
        let mut values = values.collect::<mlua::Result<Vec<_>>>()?;
        values.resize(count, Value::Null);
        let host = lua.app_data_mut::<Host>();
        let mut host = host.ok_or_else(|| {
            let text = format!("{name}: it only works inside of a function such as `on_tick`");
            mlua::Error::runtime(text)
        })?;
        let result = function.call(|it| it.call(&mut *host, &values));
        let result = result.unwrap_or_else(|| Err(NetworkError::new("its plugin stopped")));
        to_lua(lua, &result.map_err(fail)?)
    })
}

/// Adds the functions that only work while the file is read, and `print`.
///
/// # Arguments
///
/// * `lua` - The state of Lua.
/// * `globals` - What every script can use.
fn add_declarations(lua: &Lua, globals: &Table) -> mlua::Result<()> {
    let transport = lua.create_function(|lua, name: String| {
        declare(lua, |declared| {
            declared.protocol.transport = name;
            Ok(())
        })
    })?;
    globals.raw_set("transport", transport)?;
    let rate = lua.create_function(|lua, rate: f64| {
        declare(lua, |declared| {
            declared.protocol.rate = rate;
            Ok(())
        })
    })?;
    globals.raw_set("rate", rate)?;
    let message = lua.create_function(|lua, (name, content): (String, Table)| {
        let message = read_message(name, &content);
        let message = message.map_err(|error| mlua::Error::runtime(problem(error)))?;
        declare(lua, |declared| {
            declared.protocol.messages.push(message);
            Ok(())
        })
    })?;
    globals.raw_set("message", message)?;
    for moment in Moment::ALL {
        let name = moment.function();
        let add = lua.create_function(move |lua, given: Variadic<LuaValue>| {
            let handler = read_handler(moment, &given)?;
            declare(lua, |declared| {
                declared.handlers.push(handler);
                Ok(())
            })
        })?;
        globals.raw_set(name, add)?;
    }
    let print = lua.create_function(|lua, given: Variadic<LuaValue>| {
        let texts = given.iter().map(LuaValue::to_string);
        let text = texts.collect::<mlua::Result<Vec<_>>>()?.join(" ");
        if let Some(mut host) = lua.app_data_mut::<Host>() {
            network_types::GameHost::log(&mut *host, text);
        }
        Ok(())
    })?;
    globals.raw_set("print", print)
}

/// Changes what the script declares. Fails if the file is already read.
///
/// # Arguments
///
/// * `lua` - The state of Lua.
/// * `change` - What to do with it.
fn declare(lua: &Lua, change: impl FnOnce(&mut Declared) -> mlua::Result<()>) -> mlua::Result<()> {
    let late = "it can only be declared at the start, outside of functions";
    let declared = lua.app_data_mut::<Declared>();
    change(&mut *declared.ok_or_else(|| mlua::Error::runtime(late))?)
}

/// A message, from the table that describes it.
///
/// # Arguments
///
/// * `name` - Its name.
/// * `content` - The table.
fn read_message(name: String, content: &Table) -> mlua::Result<Message> {
    let known = ["from", "reliable", "ordered", "fields"];
    for pair in content.pairs::<String, LuaValue>() {
        let (option, _) = pair?;
        if !known.contains(&&*option) {
            let text = format!("`{name}` has an unknown option `{option}`");
            return Err(mlua::Error::runtime(text));
        }
    }
    let sender = content.get::<Option<String>>("from")?;
    let sender = sender.map_or(Ok(Sender::default()), |sender| {
        let wrong = || format!("`from` is \"client\", \"server\" or \"any\", not \"{sender}\"");
        Sender::from_name(&sender).ok_or_else(|| mlua::Error::runtime(wrong()))
    });
    let fields = content.get::<Option<Vec<Table>>>("fields")?;
    let fields = fields.unwrap_or_default();
    let fields = fields.iter().map(read_field);
    Ok(Message {
        sender: sender?,
        is_reliable: content.get::<Option<bool>>("reliable")?.unwrap_or(false),
        is_ordered: content.get::<Option<bool>>("ordered")?.unwrap_or(false),
        fields: fields.collect::<mlua::Result<_>>()?,
        name,
    })
}

/// A field, from a table such as `{ "name", "kind", option = number }`.
///
/// # Arguments
///
/// * `content` - The table.
fn read_field(content: &Table) -> mlua::Result<Field> {
    let part = |index: i64| {
        let part = content.get::<Option<String>>(index)?;
        part.ok_or_else(|| mlua::Error::runtime("a field needs a name and a kind"))
    };
    let mut options = BTreeMap::new();
    for pair in content.pairs::<LuaValue, LuaValue>() {
        if let (LuaValue::String(name), value) = pair? {
            let name = name.to_string_lossy();
            let wrong = || mlua::Error::runtime(format!("`{name}` is not a number"));
            let number = value
                .as_f64()
                .or_else(|| value.as_i64().map(|it| it as f64));
            let number = number.filter(|it| it.is_finite());
            options.insert(name.clone(), number.ok_or_else(wrong)?);
        }
    }
    Ok(Field {
        name: part(1)?,
        kind: part(2)?,
        options,
    })
}

/// A function to call, from what the script gave.
///
/// # Arguments
///
/// * `moment` - When it happens.
/// * `given` - What the script gave: a choice if the moment has one, then the function.
fn read_handler(moment: Moment, given: &[LuaValue]) -> mlua::Result<Handler> {
    let name = moment.function();
    let (choice, run) = match (moment.choice(), given) {
        (Some(_), [LuaValue::String(choice), LuaValue::Function(run)]) => {
            (Some(choice.to_string_lossy()), run)
        }
        (None, [LuaValue::Function(run)]) => (None, run),
        (Some(ParameterKind::Side), _) => {
            let text = format!("{name}: it takes \"client\" or \"server\", then a function");
            return Err(mlua::Error::runtime(text));
        }
        (Some(_), _) => {
            let text = format!("{name}: it takes the name of a message, then a function");
            return Err(mlua::Error::runtime(text));
        }
        (None, _) => return Err(mlua::Error::runtime(format!("{name}: it takes a function"))),
    };
    Ok(Handler {
        moment,
        choice,
        run: run.clone(),
    })
}

/// Refuses functions that wait for something that does not exist. They would never do
/// anything, without a word.
///
/// # Arguments
///
/// * `protocol` - The messages that exist.
/// * `handlers` - The functions.
fn check_handlers(protocol: &Protocol, handlers: &[Handler]) -> Result<(), NetworkError> {
    for handler in handlers {
        let choice = handler.choice.as_deref().unwrap_or_default();
        let is_known = match handler.moment.choice() {
            Some(ParameterKind::Side) => Side::from_name(choice).is_some(),
            Some(_) => protocol.message(choice).is_some(),
            None => true,
        };
        if !is_known {
            let name = handler.moment.function();
            let text = format!("{name}: there is no `{choice}`");
            return Err(NetworkError::new(text));
        }
    }
    Ok(())
}
