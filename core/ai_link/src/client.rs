use crate::host::{LONGEST_TIME, has_ended, lock, to_hex};
use crate::listened::Listened;
use crate::wire::{Greeting, Hello, Proof, is_proof, receive, send};
use crate::{Place, Reply};
use serde_json::Value;
use std::io::{self, BufReader};
use std::net::{Ipv4Addr, Shutdown, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long the editor has to show that it is the editor.
const GREETING_TIME: Duration = Duration::from_secs(5);

/// The side of the AI: gives its calls to the editor that is open.
pub struct Client {
    /// See [`Place::folder`].
    folder: PathBuf,
    /// Name of the AI.
    name: Arc<Mutex<String>>,
    connection: Option<Connection>,
    current: Current,
}

/// The call that is being made, for another thread to stop it.
#[derive(Clone, Default)]
pub(crate) struct Current(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    stream: Option<TcpStream>,
    is_stopped: bool,
}

struct Connection {
    reader: BufReader<Listened>,
    place: Place,
}

impl Client {
    /// Prepares a client. It connects with the first call.
    ///
    /// # Arguments
    ///
    /// * `folder` - Where the editor writes how to connect, see [`Place::folder`].
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            name: Arc::new(Mutex::new("AI".to_owned())),
            connection: None,
            current: Current::default(),
        }
    }

    /// What the user reads. It can be changed until the first call.
    pub fn name(&self) -> Arc<Mutex<String>> {
        self.name.clone()
    }

    pub(crate) fn current(&self) -> Current {
        self.current.clone()
    }

    /// Asks the editor to do something. If the connection is lost, the call is not made
    /// again, since it may be done.
    ///
    /// It connects again if the editor was closed, or opened again, since the last
    /// call.
    ///
    /// # Arguments
    ///
    /// * `call` - A [`Call`](crate::Call), which the editor checks: it may be newer.
    pub fn call(&mut self, call: &Value) -> Reply {
        let Ok(place) = Place::read(&self.folder) else {
            return Reply::error(NOT_OPEN);
        };
        let is_old = |connection: &Connection| {
            connection.place != place
                || has_ended(&connection.reader.get_ref().stream).unwrap_or(true)
        };
        self.connection.take_if(|connection| is_old(connection));
        let connection = match self.connection.take() {
            Some(connection) => Ok(connection),
            None => Connection::open(place, &lock(&self.name)),
        };
        let Ok(mut connection) = connection else {
            return Reply::error(NOT_OPEN);
        };
        let stream = connection.reader.get_ref().stream.try_clone().ok();
        if !self.current.follow(stream) {
            return Reply::error("The call was given up.");
        }
        let reply = connection.call(call);
        self.current.follow(None);
        match reply {
            Ok(reply) => {
                self.connection = Some(connection);
                reply
            }
            Err(error) => Reply::error(format!(
                "The connection with the editor was lost, the call may be done or not: {error}"
            )),
        }
    }
}

const NOT_OPEN: &str = "The editor cannot be reached. Ask the user to open it, then to allow the \
                        connection in the menu Extensions > Connect an AI, which is \
                        `Connexion d'une IA` in French.";

impl Current {
    /// The editor sees that nobody waits for the answer anymore.
    pub fn stop(&self) {
        let mut state = lock(&self.0);
        state.is_stopped = true;
        if let Some(stream) = state.stream.take() {
            _ = stream.shutdown(Shutdown::Both);
        }
    }

    /// Forgets that the last call was stopped.
    pub fn start(&self) {
        lock(&self.0).is_stopped = false;
    }

    /// Returns `false` if the call is already stopped.
    ///
    /// # Arguments
    ///
    /// * `stream` - The connection of the call that starts, or `None` once it is over.
    fn follow(&self, stream: Option<TcpStream>) -> bool {
        let mut state = lock(&self.0);
        state.stream = stream;
        !state.is_stopped
    }
}

impl Connection {
    /// Connects to the editor. The token is only sent once the other side has shown that it
    /// knows it: the editor may have crashed, and another program may have its port.
    ///
    /// The editor answers in time, unless its program is stopped: this is why reads have a
    /// limit.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the editor listens.
    /// * `name` - The name of the AI.
    fn open(place: Place, name: &str) -> io::Result<Self> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, place.port))?;
        stream.set_nodelay(true)?;
        let mut reader = BufReader::new(Listened::new(stream.try_clone()?, GREETING_TIME));
        let mut challenge = [0; 32];
        getrandom::fill(&mut challenge).map_err(io::Error::other)?;
        let challenge = to_hex(&challenge);
        send(
            &mut stream,
            &Greeting {
                challenge: challenge.clone(),
            },
        )?;
        let proof = receive::<Proof>(&mut reader)?;
        if !proof.is_some_and(|proof| is_proof(&place.token, &challenge, &proof.proof)) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let hello = Hello {
            token: place.token.clone(),
            name: name.to_owned(),
        };
        send(&mut stream, &hello)?;
        reader.get_mut().trust(Some(LONGEST_TIME + GREETING_TIME))?;
        Ok(Self { reader, place })
    }

    /// Sends a call, and waits for its answer.
    ///
    /// # Arguments
    ///
    /// * `call` - The call.
    fn call(&mut self, call: &Value) -> io::Result<Reply> {
        send(&mut self.reader.get_mut().stream, call)?;
        receive(&mut self.reader)?.ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
    }
}
