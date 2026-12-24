//! From what an AI writes to what the editor gets, and back.

use ai_link::{Call, Client, Host, Place, Reply, serve};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

/// Sends messages, and gives what is answered.
fn speak(client: &mut Client, messages: &[Value]) -> Vec<Value> {
    let input: String = messages
        .iter()
        .map(|message| format!("{message}\n"))
        .collect();
    let mut output = Vec::new();
    serve(input.as_bytes(), &mut output, client).unwrap();
    let lines = output.split(|byte| *byte == b'\n');
    let lines = lines.filter(|line| !line.is_empty());
    lines
        .map(|line| serde_json::from_slice(line).unwrap())
        .collect()
}

fn call(name: &str, arguments: Value) -> Value {
    let params = json!({ "name": name, "arguments": arguments });
    json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": params })
}

/// An editor that answers to `count` calls with what it understood.
fn run_editor(folder: &Path, count: usize) -> thread::JoinHandle<Vec<String>> {
    let (wake, woken) = channel();
    let host = Host::open(folder, move || _ = wake.send(())).unwrap();
    thread::spawn(move || {
        let mut left = count;
        let mut clients = Vec::new();
        while left > 0 {
            woken.recv_timeout(Duration::from_secs(20)).unwrap();
            while let Some(job) = host.next_job() {
                let reply = match &job.call {
                    Ok(call) => Reply::text(format!("{call:?}")),
                    Err(error) => Reply::error(error),
                };
                clients = host.clients();
                job.answer(reply);
                left -= 1;
            }
        }
        // For the last answer to leave.
        while !host.clients().is_empty() {
            woken.recv_timeout(Duration::from_secs(20)).unwrap();
        }
        clients
    })
}

#[test]
fn an_ai_calls_the_editor() {
    let folder = tempfile::tempdir().unwrap();
    let editor = run_editor(folder.path(), 2);
    let mut client = Client::new(folder.path().to_owned());
    let hello = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "clientInfo": { "name": "tester" } },
    });
    let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let messages = [
        hello,
        ready,
        call("select_objects", json!({ "objects": ["4v1"] })),
        call("wait", json!({})),
    ];
    let answers = speak(&mut client, &messages);
    assert_eq!(answers.len(), 3);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    let objects = vec!["4v1".to_owned()];
    let expected = format!("{:?}", Call::SelectObjects { objects });
    assert_eq!(answers[1]["result"]["content"][0]["text"], expected);
    assert_eq!(answers[1]["result"]["isError"], false);
    // The editor tells what is missing.
    assert_eq!(answers[2]["result"]["isError"], true);
    let error = answers[2]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(error.contains("seconds"), "{error}");
    drop(client);
    assert_eq!(editor.join().unwrap(), ["tester"]);
    assert!(Place::read(folder.path()).is_err());
}

#[test]
fn an_editor_that_is_opened_again_is_found() {
    let folder = tempfile::tempdir().unwrap();
    let mut client = Client::new(folder.path().to_owned());
    let messages = [call("describe_editor", json!({}))];
    let is_error = |answers: &[Value]| answers[0]["result"]["isError"] == true;
    assert!(is_error(&speak(&mut client, &messages)));
    for _ in 0..2 {
        let host = Host::open(folder.path(), || ()).unwrap();
        let place = Place::read(folder.path()).unwrap();
        thread::scope(|scope| {
            let answers = scope.spawn(|| speak(&mut client, &messages));
            let job = loop {
                match host.next_job() {
                    Some(job) => break job,
                    None => thread::sleep(Duration::from_millis(1)),
                }
            };
            job.answer(Reply::text("here"));
            assert!(!is_error(&answers.join().unwrap()));
        });
        drop(host);
        assert!(TcpStream::connect(("127.0.0.1", place.port)).is_err());
    }
    assert!(is_error(&speak(&mut client, &messages)));
}

#[test]
fn nobody_gets_in_without_the_token() {
    let folder = tempfile::tempdir().unwrap();
    let host = Host::open(folder.path(), || ()).unwrap();
    let place = Place::read(folder.path()).unwrap();
    for hello in [
        r#"{"token":"0000","name":"thief"}"#,
        "POST / HTTP/1.1",
        r#"{"name":"describe_editor","arguments":{}}"#,
    ] {
        let mut stream = TcpStream::connect(("127.0.0.1", place.port)).unwrap();
        let call = r#"{"name":"describe_editor","arguments":{}}"#;
        // It can be closed before everything is sent.
        _ = write!(stream, "{hello}\n{call}\n");
        let mut answer = String::new();
        _ = BufReader::new(stream).read_line(&mut answer);
        assert_eq!(answer, "", "{hello}");
    }
    assert!(host.next_job().is_none());
    assert!(host.clients().is_empty());
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_the_token() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("private");
    let _host = Host::open(&place, || ()).unwrap();
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&place), 0o700);
    assert_eq!(mode(&place.join("editor.json")), 0o600);
}

#[test]
fn what_is_not_the_protocol_is_refused() {
    let mut client = Client::new("/nowhere".into());
    let mut output = Vec::new();
    serve(&b"hello\n"[..], &mut output, &mut client).unwrap();
    assert!(String::from_utf8(output).unwrap().contains("-32700"));
    let unknown = json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" });
    let answers = speak(&mut client, &[unknown, call("destroy", json!({}))]);
    assert_eq!(answers[0]["error"]["code"], -32601);
    assert_eq!(answers[1]["error"]["code"], -32602);
}
