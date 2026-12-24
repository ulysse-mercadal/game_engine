use serde::{Deserialize, Serialize};
use std::env::{home_dir, var_os};
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const FILE: &str = "editor.json";

/// Where the editor listens. The token shows that whoever connects can read the files of the
/// user: other programs of this computer, or a web page, can try too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub port: u16,
    pub token: String,
}

impl Place {
    /// The folder where the editor writes it, for this user only.
    pub fn folder() -> Option<PathBuf> {
        let runtime = || var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        let parent = if cfg!(windows) {
            var_os("LOCALAPPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            home_dir().map(|home| home.join("Library/Application Support"))
        } else {
            runtime().or_else(|| home_dir().map(|home| home.join(".local/share")))
        };
        Some(parent?.join("game_engine"))
    }

    pub fn read(folder: &Path) -> io::Result<Self> {
        let file = File::open(folder.join(FILE))?;
        Ok(serde_json::from_reader(file)?)
    }

    /// Whether an editor wrote its own.
    pub(crate) fn is_written(folder: &Path) -> bool {
        folder.join(FILE).exists()
    }

    /// Replaces the one of another editor.
    pub(crate) fn write(&self, folder: &Path) -> io::Result<()> {
        private_folder(folder)?;
        let draft = folder.join(format!("{FILE}.{}", std::process::id()));
        _ = std::fs::remove_file(&draft);
        let mut file = private_file(&draft)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        std::fs::rename(&draft, folder.join(FILE))
    }

    /// Does nothing if another editor wrote its own since.
    pub(crate) fn remove(&self, folder: &Path) {
        if Self::read(folder).is_ok_and(|current| current == *self) {
            _ = std::fs::remove_file(folder.join(FILE));
        }
    }
}

fn private_folder(folder: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// On Windows, the folder already belongs to the user.
fn private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
