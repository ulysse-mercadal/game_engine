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
    /// For what has no material.
    pub default_material: String,
}

impl Names {
    pub fn new(model: &ImportedModel, document: &Document) -> Self {
        let images = document.textures().map(|texture| {
            let image = texture.source();
            texture.name().or(image.name()).map(str::to_owned)
        });
        let materials = document.materials().map(|it| it.name().map(str::to_owned));
        let meshes = document.meshes().map(|it| it.name().map(str::to_owned));
        Self {
            images: choose(model, "image", images.collect()),
            materials: choose(model, "material", materials.collect()),
            meshes: choose(model, "mesh", meshes.collect()),
            default_material: model.name("default material"),
        }
    }
}

/// Uses the position in the file for what has no name, or shares it with another.
fn choose(model: &ImportedModel, kind: &str, names: Vec<Option<String>>) -> Vec<String> {
    let mut uses = HashMap::new();
    for name in names.iter().flatten() {
        *uses.entry(name).or_insert(0) += 1;
    }
    let chosen = names.iter().enumerate().map(|(index, name)| match name {
        Some(name) if uses[name] == 1 => model.name(&format!("{kind}/{name}")),
        _ => model.name(&format!("{kind}#{index}")),
    });
    chosen.collect()
}
