use crate::listened::Listened;
use crate::wire::{Greeting, Hello, Proof, prove, receive, send};
use crate::{Call, Place, Reply};
use std::io::{self, BufRead, BufReader};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Whoever connects has this long to show the token.
const HELLO_TIME: Duration = Duration::from_secs(5);
/// How many can be connected without having shown it. The others are sent away.
const MOST_UNKNOWN: usize = 8;
/// How long the editor has to answer. It draws nothing while its window is hidden.
pub(crate) const ANSWER_TIME: Duration = Duration::from_secs(60);
/// The same in all, when it [tells that it still works](Job::is_going_on).
pub(crate) const LONGEST_TIME: Duration = Duration::from_secs(600);
/// How long another editor has to accept a connection. The window waits meanwhile.
const OPEN_TIME: Duration = Duration::from_millis(50);
/// How often to look whether whoever asked is still there.
const WATCH_PERIOD: Duration = Duration::from_millis(200);

/// The side of the editor: gives what every AI asks.
pub struct Host {
    place: Place,
    folder: PathBuf,
    jobs: Receiver<Job>,
    shared: Arc<Shared>,
    listening: Option<JoinHandle<()>>,
}

/// What the threads that listen know.
struct Shared {
    token: String,
    jobs: Mutex<Sender<Job>>,
    /// Those that are connected.
    clients: Mutex<Vec<(String, TcpStream)>>,
    unknown: AtomicUsize,
    is_closed: AtomicBool,
    /// Called when there is something new.
    wake: Box<dyn Fn() + Send + Sync>,
}

/// A call to answer.
pub struct Job {
    /// Or why it makes no sense.
    pub call: Result<Call, String>,
    end: Instant,
    deadline: Arc<Mutex<Instant>>,
    has_left: Arc<AtomicBool>,
    reply: Sender<Reply>,
}

impl Job {
    /// Nobody waits for the answer anymore, so it must not be done.
    pub fn is_late(&self) -> bool {
        Instant::now() >= *lock(&self.deadline) || self.has_left.load(Ordering::Acquire)
    }

    /// Tells that it is being done, for whoever asked to wait longer.
    pub fn is_going_on(&self) {
        *lock(&self.deadline) = (Instant::now() + ANSWER_TIME).min(self.end);
    }

    /// Sends the answer, unless whoever asked has left.
    ///
    /// # Arguments
    ///
    /// * `reply` - The answer.
    pub fn answer(self, reply: Reply) {
        _ = self.reply.send(reply);
    }
}

impl Host {
    /// Starts to listen, for programs of this computer only.
    ///
    /// # Arguments
    ///
    /// * `folder` - Where to write how to connect, see [`Place::folder`].
    /// * `wake` - Called from another thread when there is a job, or when who is connected
    ///   changes.
    ///
    /// # Errors
    ///
    /// Fails if no port can be opened, if the folder cannot be written, or if the system
    /// cannot give a token or a thread.
    pub fn open(folder: &Path, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let place = Place {
            port: listener.local_addr()?.port(),
            token: new_token()?,
        };
        let (sender, jobs) = channel();
        let shared = Arc::new(Shared {
            token: place.token.clone(),
            jobs: Mutex::new(sender),
            clients: Mutex::default(),
            unknown: AtomicUsize::new(0),
            is_closed: AtomicBool::new(false),
            wake: Box::new(wake),
        });
        place.write(folder)?;
        let mut host = Self {
            place,
            folder: folder.to_owned(),
            jobs,
            shared,
            listening: None,
        };
        let shared = host.shared.clone();
        host.listening = Some(start(move || shared.listen(&listener))?);
        Ok(host)
    }

    /// Lets AIs find this editor again once another one, that was opened later, is closed
    /// or has crashed. To call from time to time.
    ///
    /// If the file cannot be written, the next call tries again.
    pub fn keep_place(&self) {
        let is_kept = |place: Place| place == self.place || is_open(place.port);
        if !Place::read(&self.folder).is_ok_and(is_kept) {
            _ = self.place.write(&self.folder);
        }
    }

    /// The next call. Those that nobody waits for are left out.
    pub fn next_job(&self) -> Option<Job> {
        self.jobs.try_iter().find(|job| !job.is_late())
    }

    /// Names of those that are connected.
    pub fn clients(&self) -> Vec<String> {
        let clients = lock(&self.shared.clients);
        clients.iter().map(|(name, _)| name.clone()).collect()
    }
}

impl Drop for Host {
    /// It connects to itself, for the thread that listens to see that it is over.
    fn drop(&mut self) {
        self.place.remove(&self.folder);
        self.shared.is_closed.store(true, Ordering::Release);
        for (_, client) in lock(&self.shared.clients).drain(..) {
            _ = client.shutdown(Shutdown::Both);
        }
        let woken = TcpStream::connect((Ipv4Addr::LOCALHOST, self.place.port));
        if let Some(listening) = self.listening.take().filter(|_| woken.is_ok()) {
            _ = listening.join();
        }
    }
}

impl Shared {
    /// Accepts whoever connects, each with its own thread, until the host is closed. Those
    /// that come when too many have not shown the token yet are sent away.
    ///
    /// An error, such as too many open files, can get better, so it then waits a little. An
    /// error while serving someone is ignored: whoever left finds out by itself.
    ///
    /// # Arguments
    ///
    /// * `listener` - Where they connect.
    fn listen(self: &Arc<Self>, listener: &TcpListener) {
        for stream in listener.incoming() {
            if self.is_closed.load(Ordering::Acquire) {
                return;
            }
            let Ok(stream) = stream else {
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            if self.unknown.fetch_add(1, Ordering::AcqRel) >= MOST_UNKNOWN {
                self.unknown.fetch_sub(1, Ordering::AcqRel);
                continue;
            }
            let shared = self.clone();
            let started = start(move || _ = shared.welcome(stream));
            if started.is_err() {
                self.unknown.fetch_sub(1, Ordering::AcqRel);
            }
        }
    }

    /// Serves someone until it leaves, if it has the token.
    ///
    /// # Arguments
    ///
    /// * `stream` - The connection.
    fn welcome(&self, mut stream: TcpStream) -> io::Result<()> {
        let hello = self.greet(&mut stream);
        self.unknown.fetch_sub(1, Ordering::AcqRel);
        let Some((name, mut reader)) = hello? else {
            return Ok(());
        };
        let port = stream.peer_addr()?.port();
        {
            let mut clients = lock(&self.clients);
            if self.is_closed.load(Ordering::Acquire) {
                return Ok(());
            }
            clients.push((name, stream.try_clone()?));
        }
        (self.wake)();
        let result = self.serve(&mut reader, stream);
        let is_other = |client: &TcpStream| client.peer_addr().is_ok_and(|it| it.port() != port);
        lock(&self.clients).retain(|(_, client)| is_other(client));
        (self.wake)();
        result
    }

    /// Shows that this is the editor, then gives the name of whoever has the token, and what
    /// reads the calls that follow.
    ///
    /// # Arguments
    ///
    /// * `stream` - The connection.
    fn greet(&self, stream: &mut TcpStream) -> io::Result<Option<(String, BufReader<Listened>)>> {
        let mut reader = BufReader::new(Listened::new(stream.try_clone()?, HELLO_TIME));
        let Some(greeting) = receive::<Greeting>(&mut reader)? else {
            return Ok(None);
        };
        let proof = prove(&self.token, &greeting.challenge)?;
        send(stream, &Proof { proof })?;
        let hello = receive::<Hello>(&mut reader)?;
        let hello = hello.filter(|hello| hello.token == self.token);
        reader.get_mut().trust(None)?;
        Ok(hello.map(|hello| (hello.name, reader)))
    }

    /// Passes on each call, and sends its answer, until the other side leaves.
    ///
    /// # Arguments
    ///
    /// * `reader` - What reads the calls.
    /// * `stream` - Where to send the answers.
    fn serve(&self, reader: &mut impl BufRead, mut stream: TcpStream) -> io::Result<()> {
        while let Some(call) = receive::<serde_json::Value>(reader)? {
            let (reply, answer) = channel();
            let has_left = Arc::new(AtomicBool::new(false));
            let deadline = Arc::new(Mutex::new(Instant::now() + ANSWER_TIME));
            let job = Job {
                call: serde_json::from_value(call).map_err(|error| error.to_string()),
                end: Instant::now() + LONGEST_TIME,
                deadline: deadline.clone(),
                has_left: has_left.clone(),
                reply,
            };
            if lock(&self.jobs).send(job).is_err() {
                return Ok(());
            }
            (self.wake)();
            let answer = loop {
                match answer.recv_timeout(WATCH_PERIOD) {
                    Ok(answer) => break answer,
                    Err(RecvTimeoutError::Timeout) if Instant::now() < *lock(&deadline) => {}
                    Err(_) => break Reply::error(NO_ANSWER),
                }
                if has_ended(&stream)? {
                    has_left.store(true, Ordering::Release);
                    return Ok(());
                }
            };
            send(&mut stream, &answer)?;
        }
        Ok(())
    }
}

/// Whether something listens at a port of this computer.
///
/// # Arguments
///
/// * `port` - The port.
fn is_open(port: u16) -> bool {
    let address = (Ipv4Addr::LOCALHOST, port).into();
    TcpStream::connect_timeout(&address, OPEN_TIME).is_ok()
}

const NO_ANSWER: &str = "The editor did not answer. Its window may be hidden.";

/// Whether the other side left. It must have nothing to say.
///
/// # Arguments
///
/// * `stream` - The connection.
pub(crate) fn has_ended(stream: &TcpStream) -> io::Result<bool> {
    stream.set_nonblocking(true)?;
    let peeked = stream.peek(&mut [0]);
    stream.set_nonblocking(false)?;
    let is_silent = |error: io::Error| error.kind() == io::ErrorKind::WouldBlock;
    Ok(!peeked.is_err_and(is_silent))
}

/// Runs something in a new thread. Unlike [`thread::spawn`], does not panic if the
/// system has no room for it.
///
/// # Arguments
///
/// * `run` - What to run.
fn start(run: impl FnOnce() + Send + 'static) -> io::Result<JoinHandle<()>> {
    let builder = thread::Builder::new().name("ai link".to_owned());
    builder.spawn(run)
}

fn new_token() -> io::Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(to_hex(&bytes))
}

/// Writes bytes as hexadecimal digits.
///
/// # Arguments
///
/// * `bytes` - The bytes.
pub(crate) fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Locks something, even if a thread panicked while it held it.
///
/// # Arguments
///
/// * `mutex` - What to lock.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
