//! A game on the disk, for the programs that open one.

mod arguments;
mod installed;

pub use arguments::Arguments;

use engine_api::ecs::Scene;
use render::ShaderFolder;
use render_api::Pipeline;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};

/// A game: a folder with its assets, described by a file.
#[derive(Clone, Debug)]
pub struct Project {
    pub folder: PathBuf,
    pub settings: Settings,
}

/// Content of `project.json`. Paths start from the folder of the project.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Crates of the logic plugins.
    pub plugins: Vec<String>,
    /// Those that only the editor needs, such as what draws a grid.
    #[serde(default)]
    pub editor_logic: Vec<String>,
    /// Crates of the plugins that add panels.
    pub editor_plugins: Vec<String>,
    /// How the scene is drawn.
    pub pipeline: PathBuf,
    /// Opened at the start.
    pub scene: PathBuf,
}

impl Settings {
    /// Every logic plugin that the editor loads.
    pub fn logic(&self) -> impl Iterator<Item = &String> {
        self.plugins.iter().chain(&self.editor_logic)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{}: {message}", path.display())]
pub struct ProjectError {
    path: PathBuf,
    message: String,
}

impl ProjectError {
    /// What went wrong with this file.
    ///
    /// # Arguments
    ///
    /// * `path` - Path of the file.
    /// * `error` - The reason.
    pub fn new(path: &Path, error: impl std::fmt::Display) -> Self {
        Self {
            path: path.to_owned(),
            message: error.to_string(),
        }
    }
}

impl Project {
    pub const FILE: &str = "project.json";

    /// Opens a project.
    ///
    /// # Arguments
    ///
    /// * `folder` - The folder of the project.
    ///
    /// # Errors
    ///
    /// Fails if the settings are missing or wrong.
    pub fn open(folder: impl Into<PathBuf>) -> Result<Self, ProjectError> {
        let folder = folder.into();
        let settings = read_json(&folder.join(Self::FILE))?;
        Ok(Self { folder, settings })
    }

    /// Opens a project, or the one that comes with the engine.
    ///
    /// # Arguments
    ///
    /// * `folder` - The folder of the project, if the user chose one.
    ///
    /// # Errors
    ///
    /// Fails if the settings are missing or wrong, or if the user cannot get a copy of the
    /// project of the engine.
    pub fn open_or_default(folder: Option<PathBuf>) -> Result<Self, ProjectError> {
        match folder {
            Some(folder) => Self::open(folder),
            None => Self::open(installed::default_project()?),
        }
    }

    /// Name of the folder, without its extension.
    pub fn name(&self) -> String {
        let folder = self.folder.canonicalize();
        let folder = folder.unwrap_or_else(|_| self.folder.clone());
        file_name(&folder)
    }

    /// Reads the render pipeline of the project.
    ///
    /// # Errors
    ///
    /// Fails if the file is missing or wrong.
    pub fn pipeline(&self) -> Result<Pipeline, ProjectError> {
        let path = self.folder.join(&self.settings.pipeline);
        Pipeline::from_text(&read(&path)?).map_err(|error| ProjectError::new(&path, error))
    }

    /// Where the shaders of the project are.
    pub fn shaders(&self) -> ShaderFolder {
        ShaderFolder::new(&self.folder)
    }
}

/// Reads a scene.
///
/// # Arguments
///
/// * `path` - Path of the file.
///
/// # Errors
///
/// Fails if the file is missing or wrong.
pub fn read_scene(path: &Path) -> Result<Scene, ProjectError> {
    read_json(path)
}

/// Name of a file or a folder, without its extension.
///
/// # Arguments
///
/// * `path` - Its path.
pub fn file_name(path: &Path) -> String {
    let name = path.file_stem().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// Reads a file written in JSON.
///
/// # Arguments
///
/// * `path` - Path of the file.
fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, ProjectError> {
    serde_json::from_str(&read(path)?).map_err(|error| ProjectError::new(path, error))
}

/// Reads a text.
///
/// # Arguments
///
/// * `path` - Path of the file.
fn read(path: &Path) -> Result<String, ProjectError> {
    std::fs::read_to_string(path).map_err(|error| ProjectError::new(path, error))
}
