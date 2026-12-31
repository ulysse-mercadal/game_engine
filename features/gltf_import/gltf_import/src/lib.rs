//! Reads glTF 2.0 files, `.gltf` and `.glb`.

mod clips;
mod images;
mod materials;
mod meshes;
mod names;
mod nodes;
mod resources;
mod skins;
mod validate;

use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use gltf::{Document, Gltf};
use import_types::{ImportError, ImportedModel, Importer, Importers, SourceFile};

use names::Names;
use std::path::Path;
use validate::{check_header, check_references};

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

    fn related(&self, file: &Path) -> Result<Vec<String>, ImportError> {
        resources::related(file)
    }

    fn import(&self, file: &SourceFile) -> Result<ImportedModel, ImportError> {
        let (document, blob) = parse(&file.read()?)?;
        let mut model = ImportedModel::new(file.path());
        for name in document.extensions_used().filter(is_unknown) {
            model.warn(format!("`{name}` is ignored"));
        }
        let content = FileContent {
            buffers: resources::read_buffers(file, &document, blob)?,
            names: Names::new(&model, &document),
            document,
        };
        images::import(&mut model, file, &content);
        materials::import(&mut model, &content);
        meshes::import(&mut model, &content);
        skins::import(&mut model, &content);
        clips::import(&mut model, &content);
        nodes::import(&mut model, &content)?;
        Ok(model)
    }
}

/// What the parts of the importer work on.
struct FileContent {
    document: Document,
    buffers: Vec<Vec<u8>>,
    names: Names,
}

/// Whether the importer cannot read an extension of the format.
///
/// # Arguments
///
/// * `extension` - Name of the extension.
fn is_unknown(extension: &&str) -> bool {
    !KNOWN_EXTENSIONS.contains(extension)
}

/// Returns the document, and the data that a `.glb` file has at its end.
///
/// # Arguments
///
/// * `file` - What is in the file.
fn parse(file: &[u8]) -> Result<(Document, Option<Vec<u8>>), ImportError> {
    let invalid = |error| ImportError::new(format!("this is not a valid glTF file: {error}"));
    check_header(file)?;
    let Gltf { document, blob } = Gltf::from_slice_without_validation(file).map_err(invalid)?;
    if let Some(name) = document.extensions_required().find(is_unknown) {
        let message = format!("the file needs `{name}`, which is not supported");
        return Err(ImportError::new(message));
    }
    check_references(document.as_json())?;
    let document = Document::from_json(document.into_json()).map_err(invalid)?;
    Ok((document, blob))
}
