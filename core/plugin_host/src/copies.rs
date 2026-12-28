use crate::HostError;
use crate::stamp::Stamp;
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Directory of the copies, next to the libraries. A temporary directory of the
/// system may forbid running code.
const DIRECTORY: &str = "loaded_plugins";
/// Locked for as long as the copies are in use.
const LOCK: &str = "lock";

/// Where libraries are copied before they are loaded, so that the build can
/// replace the originals. `None` if nothing can replace them, because the engine is installed
/// in a folder that cannot be written. They are then loaded from there.
pub struct Copies(Option<Run>);

/// The copies of this run.
struct Run {
    directory: TempDir,
    count: u32,
    _lock: File,
}

impl Copies {
    /// Prepares a directory for the copies of this run, and removes those of past runs.
    ///
    /// Two engines may start together, and a new directory looks unused until its own
    /// lock is held. So a lock shared by all of them is held in the meantime.
    ///
    /// # Arguments
    ///
    /// * `libraries` - Directory where the build puts the libraries.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be created or locked.
    pub fn new(libraries: &Path) -> io::Result<Self> {
        match Run::start(libraries) {
            Err(error) if is_protected(&error) => Ok(Self(None)),
            run => Ok(Self(Some(run?))),
        }
    }

    /// Returns the path of the library to load and the version of the file it was made from.
    ///
    /// Each copy has its own name, or the system would hand back the library that
    /// is already loaded.
    ///
    /// # Arguments
    ///
    /// * `library` - The original, where the build puts it.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or copied, or if it changed during the copy:
    /// loading an incomplete library would crash the process.
    pub fn copy(&mut self, library: &Path) -> Result<(PathBuf, Stamp), HostError> {
        let io_error = |source| HostError::Io {
            path: library.to_owned(),
            source,
        };
        let stamp = Stamp::of(library).map_err(io_error)?;
        let Some(run) = &mut self.0 else {
            return Ok((library.to_owned(), stamp));
        };
        let file_name = library.file_name().unwrap_or_default().to_string_lossy();
        let copy = run.directory.path();
        let copy = copy.join(format!("{}-{file_name}", run.count));
        run.count += 1;

        fs::copy(library, &copy).map_err(io_error)?;
        if Stamp::of(library).map_err(io_error)? != stamp {
            return Err(HostError::BeingWritten(library.to_owned()));
        }
        Ok((copy, stamp))
    }
}

impl Run {
    /// Prepares the directory of the copies.
    ///
    /// # Arguments
    ///
    /// * `libraries` - Directory where the build puts the libraries.
    fn start(libraries: &Path) -> io::Result<Self> {
        let parent = libraries.join(DIRECTORY);
        fs::create_dir_all(&parent)?;
        let starting = File::create(parent.join(LOCK))?;
        starting.lock()?;
        remove_unused(&parent)?;
        let directory = tempfile::Builder::new().prefix("run-").tempdir_in(parent)?;
        let lock = File::create(directory.path().join(LOCK))?;
        lock.lock()?;
        Ok(Self {
            directory,
            count: 0,
            _lock: lock,
        })
    }
}

/// Whether an error says that the user may not write there.
///
/// # Arguments
///
/// * `error` - What the system answered.
fn is_protected(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
    )
}

/// Removes what crashed engines left behind, and what Windows could not delete
/// while the libraries were loaded.
///
/// One that cannot be removed is left there, and tried again next time.
///
/// # Arguments
///
/// * `parent` - Directory that contains one directory for each run.
fn remove_unused(parent: &Path) -> io::Result<()> {
    for entry in fs::read_dir(parent)? {
        let path = entry?.path();
        if path.is_dir() && !is_in_use(&path) {
            let _ = fs::remove_dir_all(&path);
        }
    }
    Ok(())
}

/// Whether an engine that still runs holds the lock of a directory.
///
/// # Arguments
///
/// * `directory` - Directory of one run.
fn is_in_use(directory: &Path) -> bool {
    File::open(directory.join(LOCK)).is_ok_and(|lock| lock.try_lock().is_err())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unused_copies_are_removed() {
        let libraries = tempfile::tempdir().unwrap();
        let first = Copies::new(libraries.path()).unwrap();
        let abandoned = libraries.path().join(DIRECTORY).join("run-old");
        fs::create_dir(&abandoned).unwrap();
        fs::write(abandoned.join(LOCK), "").unwrap();

        let _second = Copies::new(libraries.path()).unwrap();
        assert!(first.0.unwrap().directory.path().exists());
        assert!(!abandoned.exists());
    }
}
