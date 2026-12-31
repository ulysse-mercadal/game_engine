//! Contract between the import plugin and those that read a file format.

mod files;
mod images;
mod model;
mod part;

pub use files::SourceFile;
pub use images::{ColorMap, LightMap, decode_image, image_size};
pub use model::{ImportedLight, ImportedModel, ImportedNode};
pub use part::{ImportedAsset, ImportedComponent};

use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use engine_api::ecs::{Component, Entity, Resource};
use std::collections::BTreeMap;
use std::path::Path;

engine_api::extension_point! {
    /// File formats that can be imported.
    pub Importers("import.importers"): dyn Importer
}

/// Reads a file format.
pub trait Importer: Send + Sync {
    /// Extensions of its files, in lower case and without the dot.
    fn extensions(&self) -> &[&str];

    /// Paths of the files that this one needs, from its own folder.
    ///
    /// # Arguments
    ///
    /// * `file` - The file, which can be anywhere on the disk.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read.
    fn related(&self, file: &Path) -> Result<Vec<String>, ImportError> {
        _ = file;
        Ok(Vec::new())
    }

    /// Turns a file into meshes, materials and nodes. What it cannot read but can do
    /// without goes in the warnings of the model.
    ///
    /// # Arguments
    ///
    /// * `file` - The file.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, is not valid, or needs something that the
    /// importer does not support.
    fn import(&self, file: &SourceFile) -> Result<ImportedModel, ImportError>;
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ImportError(String);

impl ImportError {
    /// An error with a message for who uses the file.
    ///
    /// # Arguments
    ///
    /// * `message` - What went wrong.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

/// Fills the entity with the content of a file, as children.
///
/// The children can be changed afterwards. When the file changes, they follow it, except for
/// what was changed here. An object whose name or parent is another one in the file counts as
/// another object. They are removed, changes included, when the path changes, or when
/// this component is removed or disabled.
/// Meshes and materials are read again each time the game starts.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "import.model", always_active)]
pub struct Model {
    /// From the folder of the assets. Nothing is read when it is empty.
    pub path: String,
}

/// What was created for a [`Model`].
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "import.spawned", always_active)]
pub struct ModelSpawned {
    /// The one that the model had.
    pub path: String,
    /// Without what they contain.
    pub children: Vec<Entity>,
    /// Of the content that they follow. Another one means that the file changed.
    pub digest: u64,
    /// The [`ModelPart::key`] of each object that was created, even if it was deleted here.
    pub keys: Vec<String>,
}

/// An object that comes from the file of a [`Model`].
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "import.part", always_active)]
pub struct ModelPart {
    /// The entity that has the [`Model`].
    pub model: Entity,
    /// Where it was created.
    pub parent: Entity,
    /// Names that lead to it in the file.
    pub key: String,
    /// What it got from the file. A component that is different now was changed here.
    pub given: Vec<GivenComponent>,
}

#[derive(Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub struct GivenComponent {
    pub id: String,
    pub digest: u64,
}

/// What happened to each file, by path.
#[derive(Resource, Debug, Default)]
#[resource(id = "import.reports")]
pub struct ImportReports(pub BTreeMap<String, ImportReport>);

/// To read a file again, for instance after an error, remove its report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportReport {
    /// It is read in the background.
    Reading,
    /// With what was left out.
    Imported(Vec<String>),
    Failed(ImportError),
}
