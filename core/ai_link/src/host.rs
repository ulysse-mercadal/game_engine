use crate::wire::{Hello, receive, send};
use crate::{Call, Place, Reply};
use std::io::{self, BufRead, BufReader, Read};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Whoever connects has this long to say who it is.
const HELLO_TIME: Duration = Duration::from_secs(5);
const LONGEST_HELLO: u64 = 4096;
/// How long the editor has to answer. It draws nothing while its window is hidden.
const ANSWER_TIME: Duration = Duration::from_secs(60);

/// The side of the editor: gives what every AI asks.
pub struct Host {
    place: Place,
    folder: PathBuf,
    jobs: Receiver<Job>,
    shared: Arc<Shared>,
}

/// What the threads that listen know.
struct Shared {
    token: String,
    jobs: Mutex<Sender<Job>>,
    /// Those that are connected.
    clients: Mutex<Vec<(String, TcpStream)>>,
    is_closed: AtomicBool,
    /// Called when there is something new.
    wake: Box<dyn Fn() + Send + Sync>,
}

/// A call to answer.
pub struct Job {
    /// Or why it makes no sense.
    pub call: Result<Call, String>,
    deadline: Instant,
    reply: Sender<Reply>,
}

impl Job {
    /// Nobody waits for the answer anymore, so it must not be done.
    pub fn is_late(&self) -> bool {
        Instant::now() >= self.deadline
    }

    pub fn answer(self, reply: Reply) {
        // It may have left.
        _ = self.reply.send(reply);
    }
}

impl Host {
    /// Starts to listen, for programs of this computer only. `folder` is where to write how to
    /// connect, see [`Place::folder`]. `wake` is called from another thread when there is a
    /// job or when who is connected changes.
    pub fn open(folder: &Path, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let place = Place {
            port: listener.local_addr()?.port(),
            token: new_token()?,
        };
        place.write(folder)?;
        let (sender, jobs) = channel();
        let shared = Arc::new(Shared {
            token: place.token.clone(),
            jobs: Mutex::new(sender),
            clients: Mutex::default(),
            is_closed: AtomicBool::new(false),
            wake: Box::new(wake),
        });
        let listening = shared.clone();
        thread::spawn(move || listening.listen(&listener));
        Ok(Self {
            place,
            folder: folder.to_owned(),
            jobs,
            shared,
        })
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
    fn drop(&mut self) {
        self.place.remove(&self.folder);
        self.shared.is_closed.store(true, Ordering::Release);
        for (_, client) in lock(&self.shared.clients).drain(..) {
            _ = client.shutdown(std::net::Shutdown::Both);
        }
        // For the thread that listens to see that it is over.
        _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.place.port));
    }
}

impl Shared {
    fn listen(self: &Arc<Self>, listener: &TcpListener) {
        for stream in listener.incoming() {
            if self.is_closed.load(Ordering::Acquire) {
                return;
            }
            let Ok(stream) = stream else {
                // Such as too many open files: it can get better.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            let shared = self.clone();
            thread::spawn(move || {
                // Whoever left finds out by itself.
                _ = shared.welcome(stream);
            });
        }
    }

    /// Serves someone until it leaves, if it has the token.
    fn welcome(&self, stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(HELLO_TIME))?;
        let mut reader = BufReader::new(stream.try_clone()?);
        let hello = receive::<Hello>(&mut (&mut reader).take(LONGEST_HELLO))?;
        let Some(hello) = hello.filter(|hello| hello.token == self.token) else {
            return Ok(());
        };
        stream.set_read_timeout(None)?;
        let port = stream.peer_addr()?.port();
        {
            let mut clients = lock(&self.clients);
            if self.is_closed.load(Ordering::Acquire) {
                return Ok(());
            }
            clients.push((hello.name, stream.try_clone()?));
        }
        (self.wake)();
        let result = self.serve(&mut reader, stream);
        let is_other = |client: &TcpStream| client.peer_addr().is_ok_and(|it| it.port() != port);
        lock(&self.clients).retain(|(_, client)| is_other(client));
        (self.wake)();
        result
    }

    fn serve(&self, reader: &mut impl BufRead, mut stream: TcpStream) -> io::Result<()> {
        while let Some(call) = receive::<serde_json::Value>(reader)? {
            let (reply, answer) = channel();
            let job = Job {
                call: serde_json::from_value(call).map_err(|error| error.to_string()),
                deadline: Instant::now() + ANSWER_TIME,
                reply,
            };
            if lock(&self.jobs).send(job).is_err() {
                return Ok(());
            }
            (self.wake)();
            let answer = answer.recv_timeout(ANSWER_TIME);
            let answer = answer.unwrap_or_else(|_| {
                Reply::error("The editor did not answer. Its window may be hidden.")
            });
            send(&mut stream, &answer)?;
        }
        Ok(())
    }
}

fn new_token() -> io::Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
