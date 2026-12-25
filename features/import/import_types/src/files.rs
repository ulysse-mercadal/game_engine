use crate::ImportError;
use std::path::{Component, Path, PathBuf};

/// The file to import, and access to those next to it.
#[derive(Clone, Debug)]
pub struct SourceFile {
    folder: PathBuf,
    path: String,
}

impl SourceFile {
    /// A file of the project. Nothing outside of the folder can be read.
    ///
    /// # Arguments
    ///
    /// * `folder` - Folder of the assets.
    /// * `path` - Path from this folder.
    pub fn new(folder: impl Into<PathBuf>, path: impl Into<String>) -> Self {
        Self {
            folder: folder.into(),
            path: path.into(),
        }
    }

    /// Path from the folder of the assets.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// What is in the file.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, or is outside of the folder of the assets.
    pub fn read(&self) -> Result<Vec<u8>, ImportError> {
        self.read_inside(Path::new(&self.path))
    }

    /// Reads a file that this one refers to.
    ///
    /// # Arguments
    ///
    /// * `path` - Path from the folder of this one.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, or is outside of the folder of the assets.
    pub fn read_neighbor(&self, path: &str) -> Result<Vec<u8>, ImportError> {
        let parent = Path::new(&self.path).parent();
        self.read_inside(&parent.unwrap_or(Path::new("")).join(path))
    }

    /// Files may come from someone else, so they cannot reach the rest of the disk.
    ///
    /// # Arguments
    ///
    /// * `path` - Path from the folder of the assets.
    fn read_inside(&self, path: &Path) -> Result<Vec<u8>, ImportError> {
        let shown = path.display();
        let inside = simplify(path);
        let inside = inside.ok_or_else(|| {
            ImportError::new(format!("`{shown}` is outside of the folder of the assets"))
        })?;
        let content = std::fs::read(self.folder.join(inside));
        content.map_err(|error| ImportError::new(format!("`{shown}` cannot be read: {error}")))
    }
}

/// Resolves the `..` of a path. `None` if it leads out of its folder.
///
/// # Arguments
///
/// * `path` - The path.
fn simplify(path: &Path) -> Option<PathBuf> {
    let mut simple = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => simple.push(name),
            Component::CurDir => {}
            Component::ParentDir if simple.pop() => {}
            _ => return None,
        }
    }
    Some(simple)
}
