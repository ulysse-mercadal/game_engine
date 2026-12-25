use gltf::Document;
use import_types::ImportedModel;
use std::collections::HashMap;

/// Names of the assets of a file. They come from the names written in the file, so
/// that scenes find the same assets after the model is changed and exported again.
pub struct Names {
    /// By texture.
    pub images: Vec<String>,
    pub materials: Vec<String>,
    pub meshes: Vec<String>,
    pub skins: Vec<String>,
    pub clips: Vec<String>,
    /// Of the nodes that move something, or that are moved.
    pub bones: Vec<String>,
    /// For what has no material.
    pub default_material: String,
}

impl Names {
    /// Chooses the names of everything in a file. Those of the bones do not have the
    /// path of the file, so that a model can play the clips of another one.
    ///
    /// # Arguments
    ///
    /// * `model` - The model that is read.
    /// * `document` - What is in the file.
    pub fn new(model: &ImportedModel, document: &Document) -> Self {
        let images = document.textures().map(|texture| {
            let image = texture.source();
            texture.name().or(image.name()).map(str::to_owned)
        });
        let materials = document.materials().map(|it| it.name().map(str::to_owned));
        let meshes = document.meshes().map(|it| it.name().map(str::to_owned));
        let skins = document.skins().map(|it| it.name().map(str::to_owned));
        let clips = document.animations().map(|it| it.name().map(str::to_owned));
        let bones = document.nodes().map(|it| it.name().map(str::to_owned));
        let bones = pick("node", bones.collect());
        Self {
            images: choose(model, "image", images.collect()),
            materials: choose(model, "material", materials.collect()),
            meshes: choose(model, "mesh", meshes.collect()),
            skins: choose(model, "skin", skins.collect()),
            clips: choose(model, "animation", clips.collect()),
            bones: bones.into_iter().map(|(_, name)| name).collect(),
            default_material: model.name("default material"),
        }
    }
}

/// Full names of the assets of a kind.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `kind` - What they are, such as `mesh`.
/// * `names` - The names of the file, in order.
fn choose(model: &ImportedModel, kind: &str, names: Vec<Option<String>>) -> Vec<String> {
    let picked = pick(kind, names).into_iter();
    let full = picked.map(|(is_named, name)| match is_named {
        true => model.name(&format!("{kind}/{name}")),
        false => model.name(&name),
    });
    full.collect()
}

/// Uses the position in the file for what has no name, or shares it with another. Also tells
/// whether each one has its own name.
///
/// # Arguments
///
/// * `kind` - What they are, such as `mesh`.
/// * `names` - The names of the file, in order.
fn pick(kind: &str, names: Vec<Option<String>>) -> Vec<(bool, String)> {
    let mut uses = HashMap::new();
    for name in names.iter().flatten() {
        *uses.entry(name).or_insert(0) += 1;
    }
    let picked = names.iter().enumerate().map(|(index, name)| match name {
        Some(name) if uses[name] == 1 => (true, name.clone()),
        _ => (false, format!("{kind}#{index}")),
    });
    picked.collect()
}
