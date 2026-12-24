//! Contract between the import plugin and those that read a file format.

mod files;
mod model;

pub use files::SourceFile;
pub use model::{ImportedLight, ImportedModel, ImportedNode};

use bevy_reflect::Reflect;
use engine_api::ecs::{Component, Resource};
use std::collections::BTreeMap;

engine_api::extension_point! {
    /// File formats that can be imported.
    pub Importers("import.importers"): dyn Importer
}

/// Reads a file format.
pub trait Importer: Send + Sync {
    /// Extensions of its files, in lower case and without the dot.
    fn extensions(&self) -> &[&str];

    /// Turns a file into meshes, materials and nodes. What it cannot read but can do
    /// without goes in the warnings of the model.
    fn import(&self, file: &SourceFile) -> Result<ImportedModel, ImportError>;
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ImportError(String);

impl ImportError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

/// Fills the entity with the content of a file, as children.
///
/// The children are only created once, so they can be changed afterwards. Meshes and
/// materials are read again each time the game starts.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "import.model")]
pub struct Model {
    /// From the folder of the assets.
    pub path: String,
}

/// Marks a [`Model`] whose children were created.
#[derive(Component, Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[component(id = "import.spawned")]
pub struct ModelSpawned;

/// What happened to each file, by path.
#[derive(Resource, Debug, Default)]
#[resource(id = "import.reports")]
pub struct ImportReports(pub BTreeMap<String, ImportReport>);

/// Warnings if the file was imported. To try again after an error, remove it.
pub type ImportReport = Result<Vec<String>, ImportError>;
