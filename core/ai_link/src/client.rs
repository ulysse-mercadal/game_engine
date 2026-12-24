use crate::wire::{Hello, receive, send};
use crate::{Place, Reply};
use serde_json::Value;
use std::io::{self, BufReader};
use std::net::{Ipv4Addr, TcpStream};
use std::path::PathBuf;

/// The side of the AI: gives its calls to the editor that is open.
pub struct Client {
    /// See [`Place::folder`].
    folder: PathBuf,
    /// Name of the AI.
    pub name: String,
    connection: Option<Connection>,
}

struct Connection {
    reader: BufReader<TcpStream>,
    place: Place,
}

impl Client {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            name: "IA".to_owned(),
            connection: None,
        }
    }

    /// `call` is a [`Call`](crate::Call), which the editor checks: it may be newer.
    pub fn call(&mut self, call: &Value) -> Reply {
        let place = match Place::read(&self.folder) {
            Ok(place) => place,
            Err(_) => return Reply::error(NOT_OPEN),
        };
        // The editor was closed, or opened again, since the last call.
        let is_old = |connection: &Connection| {
            connection.place != place || connection.has_ended().unwrap_or(true)
        };
        self.connection.take_if(|connection| is_old(connection));
        let connection = match self.connection.take() {
            Some(connection) => Ok(connection),
            None => Connection::open(place, &self.name),
        };
        let Ok(mut connection) = connection else {
            return Reply::error(NOT_OPEN);
        };
        match connection.call(call) {
            Ok(reply) => {
                self.connection = Some(connection);
                reply
            }
            // It is not asked again, since it may be done.
            Err(error) => Reply::error(format!(
                "The connection with the editor was lost, the call may be done or not: {error}"
            )),
        }
    }
}

const NOT_OPEN: &str = "The editor cannot be reached. Ask the user to open it, then to allow the \
                        connection in the menu Extensions > Connexion d'une IA.";

impl Connection {
    fn open(place: Place, name: &str) -> io::Result<Self> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, place.port))?;
        stream.set_nodelay(true)?;
        let hello = Hello {
            token: place.token.clone(),
            name: name.to_owned(),
        };
        send(&mut stream, &hello)?;
        Ok(Self {
            reader: BufReader::new(stream),
            place,
        })
    }

    /// Nothing comes between two calls, except the end.
    fn has_ended(&self) -> io::Result<bool> {
        let stream = self.reader.get_ref();
        stream.set_nonblocking(true)?;
        let is_open = matches!(
            stream.peek(&mut [0]),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock
        );
        stream.set_nonblocking(false)?;
        Ok(!is_open)
    }

    fn call(&mut self, call: &Value) -> io::Result<Reply> {
        send(self.reader.get_mut(), call)?;
        receive(&mut self.reader)?.ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
    }
}
