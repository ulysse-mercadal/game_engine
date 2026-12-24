//! Fills entities with the content of files. Other plugins read the formats.

mod spawn;

use engine_api::ecs::{Access, ChildOf, Entity, FnSystem, Phase, Resource, SystemContext, Without};
use engine_api::{Asset, Assets, Extensions, LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use import_types::{
    ImportError, ImportReports, ImportedModel, ImportedNode, Importers, Model, ModelSpawned,
    SourceFile,
};
use light_types::{DirectionalLight, PointLight};
use scene_types::{Camera, MeshInstance, Name, Transform};
use spawn::spawn_nodes;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default)]
struct ImportPlugin;

export_plugin!(ImportPlugin);

type NewModels = (
    Entity,
    &'static Model,
    Option<&'static Transform>,
    Without<ModelSpawned>,
);

impl LogicPlugin for ImportPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("import", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("light")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Model>();
        registrar.component::<ModelSpawned>();
        registrar.component::<ChildOf>();
        registrar.component::<Name>();
        registrar.component::<Transform>();
        registrar.component::<MeshInstance>();
        registrar.component::<Camera>();
        registrar.component::<PointLight>();
        registrar.component::<DirectionalLight>();
        registrar.extension_point::<Importers>();
        registrar.resource(ImportReports::default());
        registrar.resource(ModelNodes::default());
        let access = Access::new()
            .query::<NewModels>()
            .query::<&Model>()
            .read_resource::<Extensions>()
            .write_resource::<Assets>()
            .write_resource::<ImportReports>()
            .write_resource::<ModelNodes>();
        let system = FnSystem::new("import.models", access, import_models);
        registrar.system(Phase::Update, system);
    }
}

/// What was already read.
#[derive(Resource, Default)]
#[resource(id = "import.nodes")]
struct ModelNodes {
    by_path: BTreeMap<String, Vec<ImportedNode>>,
    /// See [`Extensions::revision`].
    importers: u64,
}

fn import_models(ctx: &mut SystemContext<'_>) {
    read_new_files(ctx);
    fill_new_models(ctx);
}

/// Reads the files that no report mentions. Every file is read again when a plugin
/// that reads them comes, goes or is reloaded.
fn read_new_files(ctx: &SystemContext<'_>) {
    let resources = (
        ctx.resource::<Extensions>(),
        ctx.resource_mut::<Assets>(),
        ctx.resource_mut::<ImportReports>(),
        ctx.resource_mut::<ModelNodes>(),
    );
    let (Some(extensions), Some(mut assets), Some(mut reports), Some(mut nodes)) = resources else {
        return;
    };
    let importers = extensions.revision::<Importers>();
    if nodes.importers != importers {
        nodes.importers = importers;
        reports.0.clear();
    }
    for model in ctx.query::<&Model>().iter() {
        let path = &model.path;
        if reports.0.contains_key(path) {
            continue;
        }
        nodes.by_path.remove(path);
        let file = SourceFile::new(assets.folder.clone(), path);
        let report = read(&extensions, &file).map(|model| {
            nodes.by_path.insert(path.clone(), model.nodes);
            add_all(&mut assets, model.images);
            add_all(&mut assets, model.materials);
            add_all(&mut assets, model.meshes);
            model.warnings
        });
        reports.0.insert(path.clone(), report);
    }
}

/// Reads a file with the plugin that knows its format.
fn read(extensions: &Extensions, file: &SourceFile) -> Result<ImportedModel, ImportError> {
    let extension = Path::new(file.path()).extension();
    let extension = extension.unwrap_or_default().to_string_lossy();
    let extension = extension.to_lowercase();
    let importers = extensions.get::<Importers>();
    let mut matching = importers.filter(|importer| {
        let reads = importer.call(|it| it.extensions().contains(&extension.as_str()));
        reads == Some(true)
    });
    let importer = matching.next().ok_or_else(|| {
        ImportError::new(format!("no plugin reads files ending in `.{extension}`"))
    })?;
    let result = importer.call(|importer| importer.import(file));
    result.unwrap_or_else(|| Err(ImportError::new("the plugin that reads it panicked")))
}

fn add_all<A: Asset>(assets: &mut Assets, items: Vec<(String, A)>) {
    for (name, asset) in items {
        assets.insert(name, asset);
    }
}

/// Creates the children of the models that do not have them.
fn fill_new_models(ctx: &mut SystemContext<'_>) {
    let Some(nodes) = ctx.resource::<ModelNodes>() else {
        return;
    };
    let models = ctx.query::<NewModels>();
    for (entity, model, transform, _) in models.iter() {
        let Some(nodes) = nodes.by_path.get(&model.path) else {
            continue;
        };
        let mut deferred = ctx.deferred();
        if transform.is_none() {
            deferred.insert(entity, Transform::default());
        }
        spawn_nodes(&mut deferred, entity, nodes);
        deferred.insert(entity, ModelSpawned);
    }
}
