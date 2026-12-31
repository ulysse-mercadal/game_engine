use render_api::{RenderError, ShaderSource};
use std::path::{Component, Path, PathBuf};

/// Reads shaders from a folder.
#[derive(Clone, Debug)]
pub struct ShaderFolder(PathBuf);

impl ShaderFolder {
    /// Reads the shaders of a folder.
    ///
    /// # Arguments
    ///
    /// * `folder` - Path of the folder.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self(folder.into())
    }
}

impl ShaderSource for ShaderFolder {
    /// Refuses the paths that lead out of the folder: a pipeline may come from
    /// someone else.
    fn read(&self, path: &str) -> Result<String, RenderError> {
        let mut parts = Path::new(path).components();
        if !parts.all(|part| matches!(part, Component::Normal(_) | Component::CurDir)) {
            return Err(RenderError::new(format!(
                "`{path}` leads out of the folder"
            )));
        }
        let text = std::fs::read_to_string(self.0.join(path));
        text.map_err(|error| RenderError::new(format!("`{path}` cannot be read: {error}")))
    }
}
