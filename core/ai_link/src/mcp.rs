//! The Model Context Protocol, on the standard input and output of a program.

use crate::client::Current;
use crate::host::lock;
use crate::{Client, tools};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

/// The latest version that is known here first. The others say the same for tools.
const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];

const INSTRUCTIONS: &str = "This server drives the editor of a 3D game engine, on the computer of \
    the user, who sees everything you do. Start with describe_editor. To do something, \
    find it with search_actions, read its settings with describe_actions, then use run_actions \
    with several actions at once. change_scene sets the components of objects directly. Both are \
    precise and can be undone. Take a screenshot to check the result. Only when no action does \
    it, use the window like a person does: read_window tells what is there, then click, drag, \
    type_text and press_keys. Look at read_messages when something does not work. The \
    logic of a game is in Rust plugins, that the editor reloads when they are built again.";

/// The code of JSON-RPC for a line that is not JSON.
const NOT_JSON: i32 = -32700;
/// The code of JSON-RPC for JSON that is not a message.
const NOT_A_MESSAGE: i32 = -32600;
/// The code of JSON-RPC for a method that does not exist.
const UNKNOWN_METHOD: i32 = -32601;
/// The code of JSON-RPC for arguments that a method cannot use.
const WRONG_ARGUMENTS: i32 = -32602;

/// A tool to use, with the id of the message that asks for it.
struct Asked {
    id: Value,
    call: Value,
}

/// The calls that are not done yet.
struct Calls {
    /// Ids of the messages, the current one first.
    left: Mutex<Vec<Value>>,
    current: Current,
}

/// Answers an AI until it closes the input. Calls are done one after the other by another
/// thread, for the AI to be able to give them up meanwhile.
///
/// Sending a call to the other thread cannot fail, since that thread only ends after this
/// one. It ignores the errors when it writes an answer: this one finds out that the AI is
/// gone.
///
/// # Arguments
///
/// * `input` - The messages of the AI, one for each line.
/// * `output` - Where to write the answers.
/// * `client` - What passes the calls to the editor.
///
/// # Errors
///
/// Fails if the input cannot be read, or if an answer that needs no call cannot be written.
pub fn serve(
    mut input: impl BufRead,
    output: impl Write + Send,
    client: &mut Client,
) -> io::Result<()> {
    let name = client.name();
    let calls = Calls {
        left: Mutex::default(),
        current: client.current(),
    };
    let output = Mutex::new(output);
    thread::scope(|scope| {
        let (sender, asked) = channel();
        scope.spawn(|| do_calls(asked, &calls, client, &output));
        let mut line = Vec::new();
        let result = loop {
            line.clear();
            match input.read_until(b'\n', &mut line) {
                Ok(0) => break Ok(()),
                Ok(_) if line.trim_ascii().is_empty() => continue,
                Ok(_) => {}
                Err(error) => break Err(error),
            }
            let answer = match serde_json::from_slice::<Value>(&line) {
                Ok(message) if message["method"] == "tools/call" && !message["id"].is_null() => {
                    let id = message["id"].clone();
                    match to_call(&message["params"]) {
                        Ok(call) => {
                            lock(&calls.left).push(id.clone());
                            _ = sender.send(Asked { id, call });
                            None
                        }
                        Err(error) => Some(failure(&id, WRONG_ARGUMENTS, &error)),
                    }
                }
                Ok(message) if message["method"] == "notifications/cancelled" => {
                    calls.give_up(&message["params"]["requestId"]);
                    None
                }
                Ok(message) => answer(&message, &name),
                Err(error) => Some(failure(&Value::Null, NOT_JSON, &error.to_string())),
            };
            if let Some(Err(error)) = answer.map(|answer| write(&output, &answer)) {
                break Err(error);
            }
        };
        calls.give_up_all();
        result
    })
}

/// Does the calls one after the other, until there are no more. Those that were given
/// up are not answered.
///
/// # Arguments
///
/// * `asked` - Gives the calls to do.
/// * `calls` - Those that are not answered yet.
/// * `client` - What passes them to the editor.
/// * `output` - Where to write the answers.
fn do_calls(
    asked: Receiver<Asked>,
    calls: &Calls,
    client: &mut Client,
    output: &Mutex<impl Write>,
) {
    for Asked { id, call } in asked {
        if !calls.start(&id) {
            continue;
        }
        let reply = client.call(&call);
        if calls.end(&id) {
            let answer = json!({ "jsonrpc": "2.0", "id": id, "result": reply });
            _ = write(output, &answer);
        }
    }
}

impl Calls {
    /// Starts a call. Returns `false` if it was given up.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of its message.
    fn start(&self, id: &Value) -> bool {
        let left = lock(&self.left);
        self.current.start();
        left.contains(id)
    }

    /// Ends a call. Returns `false` if it was given up.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of its message.
    fn end(&self, id: &Value) -> bool {
        let mut left = lock(&self.left);
        let position = left.iter().position(|it| it == id);
        position.map(|position| left.remove(position)).is_some()
    }

    /// Gives up a call. It is stopped if it is the first one, since those before are
    /// done or given up.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of its message.
    fn give_up(&self, id: &Value) {
        let mut left = lock(&self.left);
        let Some(position) = left.iter().position(|it| it == id) else {
            return;
        };
        left.remove(position);
        if position == 0 {
            self.current.stop();
        }
    }

    fn give_up_all(&self) {
        let mut left = lock(&self.left);
        left.clear();
        self.current.stop();
    }
}

/// Writes a message on its own line.
///
/// # Arguments
///
/// * `output` - Where to write.
/// * `message` - The message.
fn write(output: &Mutex<impl Write>, message: &Value) -> io::Result<()> {
    let mut output = lock(output);
    writeln!(output, "{message}")?;
    output.flush()
}

/// Answers a message that is not a call of a tool. `None` for what expects no answer.
///
/// An answer to a question that nobody asked needs none.
///
/// # Arguments
///
/// * `message` - The message.
/// * `name` - Where to write the name of the AI, if the message gives it.
fn answer(message: &Value, name: &Mutex<String>) -> Option<Value> {
    let Some(method) = message["method"].as_str() else {
        let is_answer = message.get("result").or(message.get("error")).is_some();
        let error = "a message is an object with a `method`";
        return (!is_answer).then(|| failure(&message["id"], NOT_A_MESSAGE, error));
    };
    let id = message.get("id")?;
    let result = match method {
        "initialize" => initialize(&message["params"], name),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        _ => {
            let error = format!("unknown method `{method}`");
            return Some(failure(id, UNKNOWN_METHOD, &error));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// An answer that says what is wrong.
///
/// # Arguments
///
/// * `id` - The id of the message.
/// * `code` - The code of the error, for JSON-RPC.
/// * `message` - What is wrong.
fn failure(id: &Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Tells the AI what this program can do, and remembers the name of the AI.
///
/// # Arguments
///
/// * `params` - What the AI tells about itself.
/// * `name` - Where to write its name.
fn initialize(params: &Value, name: &Mutex<String>) -> Value {
    let info = &params["clientInfo"];
    if let Some(given) = info["title"].as_str().or_else(|| info["name"].as_str()) {
        *lock(name) = given.chars().take(60).collect();
    }
    let wanted = params["protocolVersion"].as_str().unwrap_or_default();
    let known = VERSIONS.iter().find(|version| **version == wanted);
    json!({
        "protocolVersion": known.unwrap_or(&VERSIONS[0]),
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "game_engine", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

/// What the editor gets. It tells itself what is wrong with the arguments, for the AI to read.
///
/// # Arguments
///
/// * `params` - The name of the tool, and its arguments.
fn to_call(params: &Value) -> Result<Value, String> {
    let name = params["name"].as_str().unwrap_or_default();
    if !tools().iter().any(|tool| tool.name == name) {
        return Err(format!("unknown tool `{name}`"));
    }
    let arguments = params.get("arguments").filter(|it| !it.is_null());
    let arguments = arguments.cloned().unwrap_or_else(|| json!({}));
    Ok(json!({ "name": name, "arguments": arguments }))
}
