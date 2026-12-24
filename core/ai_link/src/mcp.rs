//! The Model Context Protocol, on the standard input and output of a program.

use crate::{Client, tools};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

/// The latest version that is known here, and those before that say the same.
const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "This server drives the editor of a 3D game engine, on the computer of \
    the user, who sees everything you do. Start with describe_editor. Prefer change_scene to \
    build, since it is precise and can be undone, and take a screenshot to check the result. \
    The window can be used like a person does: read_window tells what is there, then click, \
    drag, type_text and press_keys. Look at read_messages when something does not work. The \
    logic of a game is in Rust plugins, that the editor reloads when they are built again.";

// Codes of JSON-RPC.
const NOT_JSON: i32 = -32700;
const UNKNOWN_METHOD: i32 = -32601;
const WRONG_ARGUMENTS: i32 = -32602;

/// Answers an AI until it closes the input.
pub fn serve(input: impl BufRead, mut output: impl Write, client: &mut Client) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(message) => answer(&message, client),
            Err(error) => Some(failure(&Value::Null, NOT_JSON, &error.to_string())),
        };
        if let Some(answer) = answer {
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// `None` for what expects no answer.
fn answer(message: &Value, client: &mut Client) -> Option<Value> {
    let id = message.get("id")?;
    let method = message["method"].as_str()?;
    let result = match method {
        "initialize" => Ok(initialize(&message["params"], client)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => call(&message["params"], client),
        _ => Err((UNKNOWN_METHOD, format!("unknown method `{method}`"))),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, error)) => failure(id, code, &error),
    })
}

fn failure(id: &Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialize(params: &Value, client: &mut Client) -> Value {
    let info = &params["clientInfo"];
    if let Some(name) = info["title"].as_str().or_else(|| info["name"].as_str()) {
        client.name = name.chars().take(60).collect();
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

/// A tool that fails is a result, for the AI to read why.
fn call(params: &Value, client: &mut Client) -> Result<Value, (i32, String)> {
    let name = params["name"].as_str().unwrap_or_default();
    if !tools().iter().any(|tool| tool.name == name) {
        return Err((WRONG_ARGUMENTS, format!("unknown tool `{name}`")));
    }
    let arguments = params.get("arguments").filter(|it| !it.is_null());
    let arguments = arguments.cloned().unwrap_or_else(|| json!({}));
    let reply = client.call(&json!({ "name": name, "arguments": arguments }));
    Ok(json!(reply))
}
