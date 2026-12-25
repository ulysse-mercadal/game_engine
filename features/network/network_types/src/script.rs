use crate::{NetworkError, ParameterKind};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

/// When a script does something: `on_tick("client", function() ... end)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Moment {
    /// Once connected.
    Start,
    /// As many times per second as the protocol says.
    Tick,
    /// For each image.
    Frame,
    Receive,
    /// A player comes, for the server.
    Join,
    /// A player leaves, for the server.
    Leave,
}

impl Moment {
    pub const ALL: [Self; 6] = [
        Self::Start,
        Self::Tick,
        Self::Frame,
        Self::Receive,
        Self::Join,
        Self::Leave,
    ];

    /// Of the function that a script calls.
    pub fn function(self) -> &'static str {
        match self {
            Self::Start => "on_start",
            Self::Tick => "on_tick",
            Self::Frame => "on_frame",
            Self::Receive => "on_receive",
            Self::Join => "on_join",
            Self::Leave => "on_leave",
        }
    }

    /// The moment of a function such as `on_tick`. `None` if there is none.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the function.
    pub fn from_function(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.function() == name)
    }

    /// What the script chooses before what to do.
    pub fn choice(self) -> Option<ParameterKind> {
        match self {
            Self::Start | Self::Tick | Self::Frame => Some(ParameterKind::Side),
            Self::Receive => Some(ParameterKind::Message),
            Self::Join | Self::Leave => None,
        }
    }

    /// Usual names of what the script gets.
    pub fn gives(self) -> &'static [&'static str] {
        match self {
            Self::Start | Self::Tick | Self::Frame => &[],
            Self::Receive => &["values", "player"],
            Self::Join | Self::Leave => &["player"],
        }
    }
}

/// Where a script is on the disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptFile {
    full: PathBuf,
}

/// See [`ScriptFile::stamp`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp(SystemTime, u64);

impl ScriptFile {
    /// A script of the project, which may not exist yet.
    ///
    /// # Arguments
    ///
    /// * `folder` - Folder of the assets.
    /// * `path` - Path from this folder. It cannot lead out of it: scenes may come from someone else.
    ///
    /// # Errors
    ///
    /// Fails if the path is empty, contains `:` or `\`, or is not made only of plain
    /// names: `..`, a leading `.` or `/` are refused.
    pub fn new(folder: &Path, path: &str) -> Result<Self, NetworkError> {
        let relative = Path::new(path);
        let is_plain = |part| matches!(part, Component::Normal(_));
        let is_inside = !path.contains([':', '\\']) && relative.components().all(is_plain);
        if path.is_empty() || !is_inside {
            let message = format!("`{path}` is not a file of the project");
            return Err(NetworkError::new(message));
        }
        let full = folder.join(relative);
        Ok(Self { full })
    }

    /// Where the file is on the disk.
    pub fn path(&self) -> &Path {
        &self.full
    }

    /// What is in the file.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read.
    pub fn read(&self) -> Result<String, NetworkError> {
        let text = std::fs::read_to_string(&self.full);
        text.map_err(|error| self.problem("read", &error))
    }

    /// Changes when the file does. `None` if it is not there.
    pub fn stamp(&self) -> Option<Stamp> {
        let file = self.full.metadata().ok()?;
        Some(Stamp(file.modified().ok()?, file.len()))
    }

    /// Replaces what is in the file. Nobody ever sees a file that is only written in
    /// part.
    ///
    /// # Arguments
    ///
    /// * `text` - What to write.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn write(&self, text: &str) -> Result<(), NetworkError> {
        let write = || {
            if let Some(folder) = self.full.parent() {
                std::fs::create_dir_all(folder)?;
            }
            let name = self.full.file_name().unwrap_or_default().to_string_lossy();
            let draft = format!(".{name}.{}.tmp", std::process::id());
            let draft = self.full.with_file_name(draft);
            std::fs::write(&draft, text)?;
            std::fs::rename(&draft, &self.full).inspect_err(|_| {
                _ = std::fs::remove_file(&draft);
            })
        };
        write().map_err(|error: std::io::Error| self.problem("written", &error))
    }

    /// Tells what could not be done with the file.
    ///
    /// # Arguments
    ///
    /// * `action` - What was tried, such as `read`.
    /// * `error` - What the system answered.
    fn problem(&self, action: &str, error: &std::io::Error) -> NetworkError {
        let path = self.full.display();
        NetworkError::new(format!("`{path}` cannot be {action}: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_stays_in_the_project() {
        let file = |path| ScriptFile::new(Path::new("assets"), path);
        assert!(file("network/game.lua").is_ok());
        for path in ["", "../a.lua", "/etc/passwd", "a/../../b", "C:\\a", "a:b"] {
            assert!(file(path).is_err(), "{path}");
        }
    }
}
