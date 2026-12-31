use serde::{Deserialize, Serialize};
use std::env::{home_dir, var_os};
use std::ffi::OsString;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const FILE: &str = "editor.json";
/// Where Linux has the runtime folder of each user, named after their number.
const RUNTIME_FOLDERS: &str = "/run/user";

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
        let runtime = || {
            let variable = var_os("XDG_RUNTIME_DIR");
            runtime_folder(variable, Path::new(RUNTIME_FOLDERS), user()).map(shared)
        };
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

/// The folder for what lasts as long as the session of the user. The editor and the program that an
/// AI starts must find the same one, but some AIs only give a few variables to what they start.
/// `None` if there is none.
///
/// # Arguments
///
/// * `variable` - What the session says, if it does.
/// * `folders` - The folder with those of all the users.
/// * `user` - The number of the user, if it is known.
fn runtime_folder(
    variable: Option<OsString>,
    folders: &Path,
    user: Option<u32>,
) -> Option<PathBuf> {
    let usual = || Some(folders.join(user?.to_string())).filter(|folder| folder.is_dir());
    variable.map(PathBuf::from).or_else(usual)
}

/// The number of the user who runs this program.
#[cfg(unix)]
fn user() -> Option<u32> {
    let process = std::fs::metadata("/proc/self").ok()?;
    Some(std::os::unix::fs::MetadataExt::uid(&process))
}

/// Only Unix gives numbers to the users.
#[cfg(not(unix))]
fn user() -> Option<u32> {
    None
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_runtime_folder_is_found_without_its_variable() {
        const USER: u32 = 1000;
        let folders = tempfile::tempdir().unwrap();
        let own = folders.path().join(USER.to_string());
        std::fs::create_dir(&own).unwrap();
        let find = |variable, user| runtime_folder(variable, folders.path(), Some(user));
        assert_eq!(find(Some(own.clone().into()), USER), Some(own.clone()));
        assert_eq!(find(None, USER), Some(own));
        assert_eq!(find(None, USER + 1), None);
    }
}
