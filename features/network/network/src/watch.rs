//! The script on the disk, that the user changes while the game runs.

use network_types::{NetworkError, ScriptFile, Stamp};
use std::time::Duration;

pub struct Watch {
    /// From the folder of the project.
    pub path: String,
    file: ScriptFile,
    /// Of what was last read.
    known: Option<Stamp>,
    /// Of the last look.
    seen: Option<Stamp>,
    next: Duration,
}

const PERIOD: Duration = Duration::from_millis(200);

impl Watch {
    /// Starts to follow a file. Also gives what is in it.
    ///
    /// # Arguments
    ///
    /// * `path` - Path of the file, from the folder of the assets.
    /// * `file` - The file.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read.
    pub fn new(path: String, file: ScriptFile) -> Result<(Self, String), NetworkError> {
        let stamp = file.stamp();
        let text = file.read()?;
        let watch = Self {
            path,
            file,
            known: stamp,
            seen: stamp,
            next: Duration::ZERO,
        };
        Ok((watch, text))
    }

    /// What is in the file, if it changed since the last time. It is only read once it
    /// stops changing, because another program may still be writing it.
    ///
    /// # Arguments
    ///
    /// * `now` - Time since the start of the session.
    pub fn read(&mut self, now: Duration) -> Option<Result<String, NetworkError>> {
        if now < self.next {
            return None;
        }
        self.next = now + PERIOD;
        let stamp = self.file.stamp();
        let is_stable = std::mem::replace(&mut self.seen, stamp) == stamp;
        if !is_stable || stamp == self.known || stamp.is_none() {
            return None;
        }
        self.known = stamp;
        Some(self.file.read())
    }
}
