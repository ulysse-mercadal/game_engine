//! Fills entities with the content of files. Other plugins read the formats.

mod digest;
mod follow;
mod masks;
mod objects;

use engine_api::ecs::{Access, ChildOf, Entity, FnSystem, Phase, Resource, SystemContext, Without};
use engine_api::{
    Asset, Assets, Extensions, LogicPlugin, LogicRegistrar, Manifest, SharedExtension, Task, Tasks,
    export_plugin,
};
use follow::{empty_model, fill_model};
use import_types::{
    ImportError, ImportReport, ImportReports, ImportedModel, Importer, Importers, Model, ModelPart,
    ModelSpawned, SourceFile,
};
use light_types::{DirectionalLight, PointLight};
use masks::ReadingMasks;
use objects::Content;
use scene_types::{Camera, MeshInstance, Name, Previewed, Transform};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

#[derive(Default)]
struct ImportPlugin;

export_plugin!(ImportPlugin);

type Models = (Entity, &'static Model, Option<&'static ModelSpawned>);
/// What was created for a model that is not there anymore.
type Leftovers = (Entity, &'static ModelSpawned, Without<Model>);

impl LogicPlugin for ImportPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("import", env!("CARGO_PKG_VERSION"))
            .depends_on("scene")
            .depends_on("light")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<Model>();
        registrar.component::<ModelSpawned>();
        registrar.component::<ModelPart>();
        registrar.component::<ChildOf>();
        registrar.component::<Name>();
        registrar.component::<Transform>();
        registrar.component::<Previewed>();
        registrar.component::<MeshInstance>();
        registrar.component::<Camera>();
        registrar.component::<PointLight>();
        registrar.component::<DirectionalLight>();
        registrar.extension_point::<Importers>();
        registrar.resource(ImportReports::default());
        registrar.resource(ModelNodes::default());
        registrar.resource(ReadingMasks::default());
        let access = Access::new()
            .query::<Models>()
            .query::<Leftovers>()
            .read_resource::<Extensions>()
            .read_resource::<Tasks>()
            .write_resource::<Assets>()
            .write_resource::<ImportReports>()
            .write_resource::<ModelNodes>();
        let system = FnSystem::new("import.models", access, import_models);
        registrar.system(Phase::Update, system);
        registrar.system(Phase::Update, masks::system());
    }
}

/// What was already read, and what is being read.
#[derive(Resource, Default)]
#[resource(id = "import.nodes")]
struct ModelNodes {
    by_path: BTreeMap<String, Arc<Content>>,
    reading: BTreeMap<String, Task<Result<Contents, ImportError>>>,
    /// See [`Extensions::revision`].
    importers: u64,
    /// See [`Assets::files_revision`].
    files: u64,
}

/// What a file contains: its assets, and its objects.
type Contents = (ImportedModel, Content);

/// Reads the files of the models, and makes their children follow them.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn import_models(ctx: &mut SystemContext<'_>) {
    forget_old_files(ctx);
    read_new_files(ctx);
    take_contents(ctx);
    remove_leftovers(ctx);
    fill_models(ctx);
}

/// Every file is read again when a plugin that reads them comes, goes or is reloaded, and when
/// files change: a model also depends on others, such as its images.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn forget_old_files(ctx: &SystemContext<'_>) {
    let resources = (
        ctx.resource::<Extensions>(),
        ctx.resource::<Assets>(),
        ctx.resource_mut::<ImportReports>(),
        ctx.resource_mut::<ModelNodes>(),
    );
    let (Some(extensions), Some(assets), Some(mut reports), Some(mut nodes)) = resources else {
        return;
    };
    let current = (extensions.revision::<Importers>(), assets.files_revision());
    if (nodes.importers, nodes.files) != current {
        (nodes.importers, nodes.files) = current;
        reports.0.clear();
    }
}

/// Starts to read the files that no report mentions.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn read_new_files(ctx: &SystemContext<'_>) {
    let resources = (
        ctx.resource::<Extensions>(),
        ctx.resource::<Assets>(),
        ctx.resource::<Tasks>(),
        ctx.resource_mut::<ImportReports>(),
        ctx.resource_mut::<ModelNodes>(),
    );
    let (Some(extensions), Some(assets), Some(tasks), Some(mut reports), Some(mut nodes)) =
        resources
    else {
        return;
    };
    for model in ctx.query::<&Model>().iter() {
        let path = &model.path;
        if path.is_empty() || reports.0.contains_key(path) {
            continue;
        }
        nodes.by_path.remove(path);
        let report = match find_importer(&extensions, path) {
            Ok(importer) => {
                let file = SourceFile::new(assets.folder.clone(), path);
                let task = tasks.start(move || read(&importer, &file));
                nodes.reading.insert(path.clone(), task);
                ImportReport::Reading
            }
            Err(error) => ImportReport::Failed(error),
        };
        reports.0.insert(path.clone(), report);
    }
}

/// The plugin that knows the format of a file.
///
/// # Arguments
///
/// * `extensions` - Where the importers are.
/// * `path` - Path of the file.
fn find_importer(
    extensions: &Extensions,
    path: &str,
) -> Result<SharedExtension<dyn Importer>, ImportError> {
    let extension = Path::new(path).extension();
    let extension = extension.unwrap_or_default().to_string_lossy();
    let extension = extension.to_lowercase();
    let mut importers = extensions.get::<Importers>();
    let importer = importers.find(|importer| {
        let reads = importer.call(|it| it.extensions().contains(&extension.as_str()));
        reads == Some(true)
    });
    let error = || ImportError::new(format!("no plugin reads files ending in `.{extension}`"));
    Ok(importer.ok_or_else(error)?.share())
}

/// Reads a file, on another thread.
///
/// # Arguments
///
/// * `importer` - The one that knows its format.
/// * `file` - The file.
fn read(
    importer: &SharedExtension<dyn Importer>,
    file: &SourceFile,
) -> Result<Contents, ImportError> {
    let model = importer.call(|importer| importer.import(file));
    let model = model.ok_or_else(|| ImportError::new("the plugin that reads it panicked"))??;
    let content = Content::new(&model.nodes);
    Ok((model, content))
}

/// Gives what was read to the engine. A file that nobody asks for anymore is left out.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn take_contents(ctx: &SystemContext<'_>) {
    let resources = (
        ctx.resource_mut::<Assets>(),
        ctx.resource_mut::<ImportReports>(),
        ctx.resource_mut::<ModelNodes>(),
    );
    let (Some(mut assets), Some(mut reports), Some(mut nodes)) = resources else {
        return;
    };
    let ModelNodes {
        by_path, reading, ..
    } = &mut *nodes;
    reading.retain(|path, task| {
        if reports.0.get(path) != Some(&ImportReport::Reading) {
            return false;
        }
        let Some(content) = task.take() else {
            return true;
        };
        let content = content.unwrap_or_else(|panic| Err(ImportError::new(panic)));
        let report = match content {
            Ok((model, content)) => {
                by_path.insert(path.clone(), Arc::new(content));
                add_all(&mut assets, model.images);
                add_all(&mut assets, model.materials);
                add_all(&mut assets, model.meshes);
                for asset in model.assets {
                    asset.insert(&mut assets);
                }
                ImportReport::Imported(model.warnings)
            }
            Err(error) => ImportReport::Failed(error),
        };
        reports.0.insert(path.clone(), report);
        false
    });
}

/// Adds assets of one type.
///
/// # Arguments
///
/// * `assets` - The assets of the engine.
/// * `items` - The new ones, with their names.
fn add_all<A: Asset>(assets: &mut Assets, items: Vec<(String, A)>) {
    for (name, asset) in items {
        assets.insert(name, asset);
    }
}

/// Removes the children of what is not a model anymore.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn remove_leftovers(ctx: &mut SystemContext<'_>) {
    let leftovers = ctx.query::<Leftovers>();
    for (entity, ..) in leftovers.iter() {
        ctx.deferred().run(move |world| empty_model(world, entity));
    }
}

/// Gives the models the children that their file has now.
///
/// # Arguments
///
/// * `ctx` - What the system can use.
fn fill_models(ctx: &mut SystemContext<'_>) {
    let Some(nodes) = ctx.resource::<ModelNodes>() else {
        return;
    };
    let models = ctx.query::<Models>();
    for (entity, model, spawned) in models.iter() {
        let spawned = spawned.map(|spawned| (spawned, spawned.path == model.path));
        let mut deferred = ctx.deferred();
        if let Some((_, false)) = spawned {
            deferred.run(move |world| empty_model(world, entity));
        }
        let Some(content) = nodes.by_path.get(&model.path) else {
            continue;
        };
        if spawned.is_some_and(|(it, is_same)| is_same && it.digest == content.digest) {
            continue;
        }
        let (path, content) = (model.path.clone(), content.clone());
        deferred.run(move |world| fill_model(world, entity, path, &content));
    }
}
