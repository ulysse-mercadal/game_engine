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
        let runtime = || Some(shared(var_os("XDG_RUNTIME_DIR")?.into()));
        let parent = if cfg!(windows) {
            var_os("LOCALAPPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            home_dir().map(|home| home.join("Library/Application Support"))
        } else {
            runtime().or_else(|| home_dir().map(|home| home.join(".local/share")))
        };
        Some(parent?.join("game_engine"))
    }

    /// Reads how to connect to the editor.
    ///
    /// # Arguments
    ///
    /// * `folder` - See [`Place::folder`].
    ///
    /// # Errors
    ///
    /// Fails if no editor wrote it, or if it cannot be read.
    pub fn read(folder: &Path) -> io::Result<Self> {
        let file = File::open(folder.join(FILE))?;
        Ok(serde_json::from_reader(file)?)
    }

    /// Writes how to connect. It replaces the one of another editor.
    ///
    /// # Arguments
    ///
    /// * `folder` - See [`Place::folder`].
    pub(crate) fn write(&self, folder: &Path) -> io::Result<()> {
        private_folder(folder)?;
        let draft = folder.join(format!("{FILE}.{}", std::process::id()));
        _ = std::fs::remove_file(&draft);
        let mut file = private_file(&draft)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        std::fs::rename(&draft, folder.join(FILE))
    }

    /// Removes what was written. Does nothing if another editor wrote its own since.
    ///
    /// # Arguments
    ///
    /// * `folder` - See [`Place::folder`].
    pub(crate) fn remove(&self, folder: &Path) {
        if Self::read(folder).is_ok_and(|current| current == *self) {
            _ = std::fs::remove_file(folder.join(FILE));
        }
    }
}

/// The part of the runtime folder that all the programs of the engine see. Flatpak gives another
/// folder to each one that it starts, except for what is inside `app`.
///
/// # Arguments
///
/// * `runtime` - The runtime folder.
fn shared(runtime: PathBuf) -> PathBuf {
    match var_os("FLATPAK_ID") {
        Some(id) if is_in_flatpak() => runtime.join("app").join(id),
        _ => runtime,
    }
}

/// Whether Flatpak started this program.
pub fn is_in_flatpak() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// Creates a folder, if it does not exist yet. On Unix, only the user can open what is
/// created.
///
/// # Arguments
///
/// * `folder` - The folder to create, with its parents if they are missing.
fn private_folder(folder: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

/// Creates a file that only the user can read. On Windows, the folder already belongs
/// to the user.
///
/// # Arguments
///
/// * `path` - The file to create.
fn private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}
