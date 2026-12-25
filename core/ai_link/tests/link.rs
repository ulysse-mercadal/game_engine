//! From what an AI writes to what the editor gets, and back.

use ai_link::{Call, Client, Host, Job, Place, Reply, serve};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

/// Sends messages, and gives what is answered.
///
/// # Arguments
///
/// * `client` - What passes the calls to the editor.
/// * `messages` - The messages of the AI.
fn speak(client: &mut Client, messages: &[Value]) -> Vec<Value> {
    let input = messages.iter().map(|message| format!("{message}\n"));
    let asked = messages
        .iter()
        .filter(|message| message.get("id").is_some());
    converse(client, input.collect::<String>().as_bytes(), asked.count())
}

/// Writes `input`, and closes it once there are `count` answers.
///
/// # Arguments
///
/// * `client` - What passes the calls to the editor.
/// * `input` - What the AI writes.
/// * `count` - How many answers to wait for.
fn converse(client: &mut Client, input: &[u8], count: usize) -> Vec<Value> {
    let (reader, mut writer) = std::io::pipe().unwrap();
    let (answers, output) = std::io::pipe().unwrap();
    writer.write_all(input).unwrap();
    thread::scope(|scope| {
        scope.spawn(move || serve(BufReader::new(reader), output, client).unwrap());
        let mut lines = BufReader::new(answers).lines();
        let answers = lines.by_ref().take(count);
        let answers = answers.map(|line| serde_json::from_str(&line.unwrap()).unwrap());
        let answers = answers.collect();
        drop(writer);
        assert!(lines.next().is_none(), "there is another answer");
        answers
    })
}

/// The message that calls a tool, with the id 7.
///
/// # Arguments
///
/// * `name` - The name of the tool.
/// * `arguments` - Its arguments.
fn call(name: &str, arguments: Value) -> Value {
    call_with_id(7, name, arguments)
}

/// The message that calls a tool.
///
/// # Arguments
///
/// * `id` - The id of the message.
/// * `name` - The name of the tool.
/// * `arguments` - Its arguments.
fn call_with_id(id: u32, name: &str, arguments: Value) -> Value {
    let params = json!({ "name": name, "arguments": arguments });
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params })
}

/// Waits for a call that the editor has to answer.
///
/// # Arguments
///
/// * `host` - The side of the editor.
fn next_job(host: &Host) -> Job {
    let mut job = None;
    wait_until(|| {
        job = host.next_job();
        job.is_some()
    });
    job.unwrap()
}

/// Waits for something. Panics after 20 seconds.
///
/// # Arguments
///
/// * `is_done` - Whether the wait is over.
fn wait_until(mut is_done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(1));
    }
}

/// An editor that answers some calls with what it understood, then waits until everyone
/// has left, for the last answer to be received. Gives the names of those that were
/// connected.
///
/// # Arguments
///
/// * `folder` - Where it writes how to connect.
/// * `count` - How many calls it answers.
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
        call_with_id(2, "select_objects", json!({ "objects": ["4v1"] })),
        call_with_id(3, "wait", json!({})),
    ];
    let answers = speak(&mut client, &messages);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    let objects = vec!["4v1".to_owned()];
    let expected = format!("{:?}", Call::SelectObjects { objects });
    assert_eq!(answers[1]["result"]["content"][0]["text"], expected);
    assert_eq!(answers[1]["result"]["isError"], false);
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
            next_job(&host).answer(Reply::text("here"));
            assert!(!is_error(&answers.join().unwrap()));
        });
        drop(host);
        assert!(TcpStream::connect(("127.0.0.1", place.port)).is_err());
    }
    assert!(is_error(&speak(&mut client, &messages)));
}

/// The AI can still speak while the editor does a call.
#[test]
fn a_call_that_is_given_up_is_not_done() {
    let folder = tempfile::tempdir().unwrap();
    let host = Host::open(folder.path(), || ()).unwrap();
    let mut client = Client::new(folder.path().to_owned());
    let (reader, mut writer) = std::io::pipe().unwrap();
    let (answers, output) = std::io::pipe().unwrap();
    let serving = thread::spawn(move || serve(BufReader::new(reader), output, &mut client));
    writeln!(writer, "{}", call("describe_editor", json!({}))).unwrap();
    let first = next_job(&host);
    writeln!(writer, r#"{{"jsonrpc":"2.0","id":8,"method":"ping"}}"#).unwrap();
    let mut answers = BufReader::new(answers).lines();
    assert!(answers.next().unwrap().unwrap().contains("\"id\":8"));
    let cancel = json!({ "method": "notifications/cancelled", "params": { "requestId": 7 } });
    writeln!(writer, "{cancel}").unwrap();
    wait_until(|| first.is_late());

    writeln!(writer, "{}", call("read_messages", json!({}))).unwrap();
    let second = next_job(&host);
    assert_eq!(second.call, Ok(Call::ReadMessages {}));
    drop(writer);
    wait_until(|| second.is_late());
    serving.join().unwrap().unwrap();
    assert!(answers.next().is_none());
}

/// The connection can be closed before everything is sent, so errors are ignored.
#[test]
fn nobody_gets_in_without_the_token() {
    let folder = tempfile::tempdir().unwrap();
    let host = Host::open(folder.path(), || ()).unwrap();
    let place = Place::read(folder.path()).unwrap();
    let call = r#"{"name":"describe_editor","arguments":{}}"#;
    for hello in [
        "{\"challenge\":\"0\"}\n{\"token\":\"0000\",\"name\":\"thief\"}",
        "{\"token\":\"0000\",\"name\":\"thief\"}",
        "POST / HTTP/1.1",
        call,
    ] {
        let mut stream = TcpStream::connect(("127.0.0.1", place.port)).unwrap();
        _ = write!(stream, "{hello}\n{call}\n");
        let mut answer = String::new();
        _ = stream.read_to_string(&mut answer);
        assert!(!answer.contains("content"), "{hello}: {answer}");
    }
    assert!(host.next_job().is_none());
    assert!(host.clients().is_empty());
}

/// An editor that crashed left its place, and another program has its port.
#[test]
fn the_token_is_not_given_to_another_program() {
    let folder = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let place = Place {
        port: listener.local_addr().unwrap().port(),
        token: "secret".to_owned(),
    };
    let text = serde_json::to_string(&place).unwrap();
    std::fs::write(folder.path().join("editor.json"), text).unwrap();
    let thief = thread::spawn(move || {
        let mut stream = listener.accept().unwrap().0;
        writeln!(stream, r#"{{"proof":"0000"}}"#).unwrap();
        let heard = BufReader::new(stream).lines().map_while(Result::ok);
        heard.collect::<String>()
    });
    let mut client = Client::new(folder.path().to_owned());
    let reply = client.call(&json!({ "name": "describe_editor", "arguments": {} }));
    assert!(reply.is_error);
    assert!(!thief.join().unwrap().contains("secret"));
}

/// Most of those that say nothing are sent away at once, and the others soon.
#[test]
fn those_who_say_nothing_do_not_stay() {
    let folder = tempfile::tempdir().unwrap();
    let _host = Host::open(folder.path(), || ()).unwrap();
    let place = Place::read(folder.path()).unwrap();
    let connect = || TcpStream::connect(("127.0.0.1", place.port)).unwrap();
    let silent: Vec<_> = (0..50).map(|_| connect()).collect();
    let is_out = |mut stream: &TcpStream| matches!(stream.read(&mut [0]), Ok(0) | Err(_));
    assert!(silent.iter().all(is_out));
}

/// The second time, the other editor leaves its place behind, as if it had crashed.
#[test]
fn an_editor_is_found_again_when_the_last_one_is_closed() {
    let folder = tempfile::tempdir().unwrap();
    let first = Host::open(folder.path(), || ()).unwrap();
    let place = Place::read(folder.path()).unwrap();
    let second = Host::open(folder.path(), || ()).unwrap();
    first.keep_place();
    assert_ne!(Place::read(folder.path()).unwrap(), place);
    let left = Place::read(folder.path()).unwrap();
    drop(second);
    first.keep_place();
    assert_eq!(Place::read(folder.path()).unwrap(), place);
    let left = serde_json::to_string(&left).unwrap();
    std::fs::write(folder.path().join("editor.json"), left).unwrap();
    first.keep_place();
    assert_eq!(Place::read(folder.path()).unwrap(), place);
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
    for (wrong, code) in [
        (&b"hello\n"[..], -32700),
        (b"\xff\n", -32700),
        (b"[]\n", -32600),
    ] {
        let answers = converse(&mut client, wrong, 1);
        assert_eq!(answers[0]["error"]["code"], code);
    }
    let unknown = json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" });
    let answers = speak(&mut client, &[unknown, call("destroy", json!({}))]);
    assert_eq!(answers[0]["error"]["code"], -32601);
    assert_eq!(answers[1]["error"]["code"], -32602);
}
