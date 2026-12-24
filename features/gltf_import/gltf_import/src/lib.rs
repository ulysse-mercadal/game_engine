//! Reads glTF 2.0 files, `.gltf` and `.glb`.

mod images;
mod materials;
mod meshes;
mod nodes;
mod resources;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use gltf::Gltf;
use import_types::{ImportError, ImportedModel, Importer, Importers, SourceFile};

#[derive(Default)]
struct GltfPlugin;

export_plugin!(GltfPlugin);

impl LogicPlugin for GltfPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("gltf_import", env!("CARGO_PKG_VERSION")).depends_on("import")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<Importers>(Box::new(GltfImporter));
    }
}

struct GltfImporter;

/// Extensions of the format that this plugin follows.
const KNOWN_EXTENSIONS: [&str; 2] = ["KHR_lights_punctual", "KHR_materials_emissive_strength"];

impl Importer for GltfImporter {
    fn extensions(&self) -> &[&str] {
        &["gltf", "glb"]
    }

    fn import(&self, file: &SourceFile) -> Result<ImportedModel, ImportError> {
        let content = Gltf::from_slice(&file.read()?);
        let Gltf { document, blob } = content
            .map_err(|error| ImportError::new(format!("this is not a valid glTF file: {error}")))?;
        let is_unknown = |name: &&str| !KNOWN_EXTENSIONS.contains(name);
        if let Some(name) = document.extensions_required().find(is_unknown) {
            let message = format!("the file needs `{name}`, which is not supported");
            return Err(ImportError::new(message));
        }
        let mut model = ImportedModel::new(file.path());
        for name in document.extensions_used().filter(is_unknown) {
            model.warn(format!("`{name}` is ignored"));
        }
        if document.animations().len() + document.skins().len() > 0 {
            model.warn("animations and skins are ignored");
        }
        let buffers = resources::read_buffers(file, &document, blob)?;
        images::import(&mut model, file, &document, &buffers)?;
        materials::import(&mut model, &document);
        meshes::import(&mut model, &document, &buffers);
        nodes::import(&mut model, &document);
        Ok(model)
    }
}
