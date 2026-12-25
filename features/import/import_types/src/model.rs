use crate::{ImportedAsset, ImportedComponent};
use light_types::{DirectionalLight, PointLight};
use scene_types::{Camera, Image, Material, Mesh, MeshInstance, Transform};

/// The content of a file, in the terms of the engine.
#[derive(Clone, Debug)]
pub struct ImportedModel {
    /// Path of the file, which starts the name of every asset.
    path: String,
    pub images: Vec<(String, Image)>,
    pub materials: Vec<(String, Material)>,
    pub meshes: Vec<(String, Mesh)>,
    /// What else the file contains.
    pub assets: Vec<ImportedAsset>,
    /// Parents come before their children.
    pub nodes: Vec<ImportedNode>,
    /// What was left out.
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportedNode {
    pub name: String,
    /// Position in the list of nodes.
    pub parent: Option<usize>,
    pub transform: Transform,
    /// What it draws, one for each material.
    pub meshes: Vec<MeshInstance>,
    pub camera: Option<Camera>,
    pub light: Option<ImportedLight>,
    /// What else it has.
    pub components: Vec<ImportedComponent>,
    /// What goes with each of its meshes.
    pub mesh_components: Vec<ImportedComponent>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ImportedLight {
    Point(PointLight),
    Directional(DirectionalLight),
}

impl ImportedModel {
    /// A model with nothing in it.
    ///
    /// # Arguments
    ///
    /// * `path` - Path of its file, from the folder of the assets.
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            images: Vec::new(),
            materials: Vec::new(),
            meshes: Vec::new(),
            assets: Vec::new(),
            nodes: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Full name of an asset. It must be the same each time the file is read, because
    /// scenes keep it. Use the names written in the file rather than positions, which
    /// move when the file is changed.
    ///
    /// # Arguments
    ///
    /// * `asset` - Name of the asset in the file.
    pub fn name(&self, asset: &str) -> String {
        format!("{}#{asset}", self.path)
    }

    /// Adds a warning, unless the same one is already there.
    ///
    /// # Arguments
    ///
    /// * `message` - The warning.
    pub fn warn(&mut self, message: impl Into<String>) {
        let message = message.into();
        if !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }
}
