use std::io::{self, Read};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// The longest that anyone writes before it is known, in bytes.
const LONGEST_GREETING: usize = 4096;

/// What the other side writes, which is limited until it is known.
pub struct Listened {
    pub stream: TcpStream,
    limits: Option<Limits>,
}

struct Limits {
    /// However slowly the other side writes.
    deadline: Instant,
    /// In bytes.
    length: usize,
}

impl Listened {
    /// Reads a connection with limits, since the other side is not known yet.
    ///
    /// # Arguments
    ///
    /// * `stream` - The connection.
    /// * `time` - How long the other side has to show who it is.
    pub fn new(stream: TcpStream, time: Duration) -> Self {
        let limits = Limits {
            deadline: Instant::now() + time,
            length: LONGEST_GREETING,
        };
        Self {
            stream,
            limits: Some(limits),
        }
    }

    /// Removes the limits, now that the other side is known.
    ///
    /// # Arguments
    ///
    /// * `time` - How long each read can take. `None` waits forever.
    ///
    /// # Errors
    ///
    /// Fails if the connection refuses this limit.
    pub fn trust(&mut self, time: Option<Duration>) -> io::Result<()> {
        self.limits = None;
        self.stream.set_read_timeout(time)
    }
}

impl Read for Listened {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(limits) = &mut self.limits else {
            return self.stream.read(buffer);
        };
        let left = limits.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || limits.length == 0 {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let length = buffer.len().min(limits.length);
        let count = self.stream.read(&mut buffer[..length])?;
        limits.length -= count;
        Ok(count)
    }
}
