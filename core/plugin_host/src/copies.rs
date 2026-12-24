use crate::HostError;
use crate::stamp::Stamp;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Directory of the copies, next to the libraries. A temporary directory of the
/// system may forbid running code.
const DIRECTORY: &str = "loaded_plugins";
/// Locked for as long as the copies are in use.
const LOCK: &str = "lock";

/// Where libraries are copied before they are loaded, so that the build can
/// replace the originals.
pub struct Copies {
    directory: TempDir,
    count: u32,
    _lock: File,
}

impl Copies {
    pub fn new(libraries: &Path) -> io::Result<Self> {
        let parent = libraries.join(DIRECTORY);
        fs::create_dir_all(&parent)?;
        // Two engines may start together. Until its own lock is held, the new
        // directory looks unused.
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

    /// Returns the path of the copy and the version of the file it was made from.
    ///
    /// Each copy has its own name, or the system would hand back the library that
    /// is already loaded.
    pub fn copy(&mut self, library: &Path) -> Result<(PathBuf, Stamp), HostError> {
        let io_error = |source| HostError::Io {
            path: library.to_owned(),
            source,
        };
        let file_name = library.file_name().unwrap_or_default().to_string_lossy();
        let copy = self.directory.path();
        let copy = copy.join(format!("{}-{file_name}", self.count));
        self.count += 1;

        let stamp = Stamp::of(library).map_err(io_error)?;
        fs::copy(library, &copy).map_err(io_error)?;
        // Loading an incomplete library crashes the process.
        if Stamp::of(library).map_err(io_error)? != stamp {
            return Err(HostError::BeingWritten(library.to_owned()));
        }
        Ok((copy, stamp))
    }
}

/// Removes what crashed engines left behind, and what Windows could not delete
/// while the libraries were loaded.
fn remove_unused(parent: &Path) -> io::Result<()> {
    for entry in fs::read_dir(parent)? {
        let path = entry?.path();
        if path.is_dir() && !is_in_use(&path) {
            // Not worth failing: it will be tried again next time.
            let _ = fs::remove_dir_all(&path);
        }
    }
    Ok(())
}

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
        assert!(first.directory.path().exists());
        assert!(!abandoned.exists());
    }
}
