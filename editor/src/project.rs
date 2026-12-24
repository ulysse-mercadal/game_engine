use engine_api::ecs::Prefab;
use render::ShaderFolder;
use render_api::Pipeline;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};

/// A game that the editor works on: a folder with its assets, described by a file.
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
    /// Prefab that is opened at the start.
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

impl Project {
    pub const FILE: &str = "project.json";

    pub fn open(folder: impl Into<PathBuf>) -> Result<Self, ProjectError> {
        let folder = folder.into();
        let settings = read_json(&folder.join(Self::FILE))?;
        Ok(Self { folder, settings })
    }

    /// Name of the folder.
    pub fn name(&self) -> String {
        let folder = self.folder.canonicalize();
        let folder = folder.unwrap_or_else(|_| self.folder.clone());
        name(&folder)
    }

    pub fn scene_name(&self) -> String {
        name(&self.settings.scene)
    }

    pub fn pipeline(&self) -> Result<Pipeline, ProjectError> {
        let path = self.folder.join(&self.settings.pipeline);
        Pipeline::from_text(&read(&path)?).map_err(|error| failed(&path, error))
    }

    pub fn scene(&self) -> Result<Prefab, ProjectError> {
        read_json(&self.folder.join(&self.settings.scene))
    }

    /// What is wrong with the content of the scene.
    pub fn scene_error(&self, error: impl std::fmt::Display) -> ProjectError {
        failed(&self.folder.join(&self.settings.scene), error)
    }

    pub fn shaders(&self) -> ShaderFolder {
        ShaderFolder::new(&self.folder)
    }
}

/// Of a file or a folder, without its extension.
fn name(path: &Path) -> String {
    let name = path.file_stem().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, ProjectError> {
    serde_json::from_str(&read(path)?).map_err(|error| failed(path, error))
}

fn read(path: &Path) -> Result<String, ProjectError> {
    std::fs::read_to_string(path).map_err(|error| failed(path, error))
}

fn failed(path: &Path, error: impl std::fmt::Display) -> ProjectError {
    ProjectError {
        path: path.to_owned(),
        message: error.to_string(),
    }
}
