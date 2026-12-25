//! Reads the materials that are files of the project, and their images.

mod read;

use engine_api::ecs::{Access, FnSystem, Phase, Resource, SystemContext};
use engine_api::{Assets, LogicPlugin, LogicRegistrar, Manifest, Task, Tasks, export_plugin};
use material_types::{MaterialFiles, image_paths, is_image_file, is_material_file};
use read::{Content, ImageUse, read};
use scene_types::{Image, Material, MeshInstance};
use std::collections::BTreeMap;

#[derive(Default)]
struct MaterialPlugin;

export_plugin!(MaterialPlugin);

impl LogicPlugin for MaterialPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("material", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.component::<MeshInstance>();
        registrar.resource(MaterialFiles::default());
        registrar.resource(Reading::default());
        let access = Access::new()
            .query::<&MeshInstance>()
            .read_resource::<Tasks>()
            .write_resource::<Assets>()
            .write_resource::<MaterialFiles>()
            .write_resource::<Reading>();
        registrar.system(
            Phase::Update,
            FnSystem::new("material.files", access, read_files),
        );
    }
}

/// The files that are being read.
#[derive(Resource, Default)]
#[resource(id = "material.reading")]
struct Reading {
    tasks: BTreeMap<String, Reader>,
    /// See [`Assets::files_revision`].
    files: u64,
}

struct Reader {
    task: Task<Result<Content, String>>,
    /// The one of the asset when it started, if it was there.
    asset: Option<u64>,
}

fn read_files(ctx: &mut SystemContext<'_>) {
    let resources = (
        ctx.resource::<Tasks>(),
        ctx.resource_mut::<Assets>(),
        ctx.resource_mut::<MaterialFiles>(),
        ctx.resource_mut::<Reading>(),
    );
    let (Some(tasks), Some(mut assets), Some(mut files), Some(mut reading)) = resources else {
        return;
    };
    let mut reader = FileReader {
        tasks: &tasks,
        assets: &mut assets,
        files: &mut files,
        reading: &mut reading,
    };
    reader.follow_disk();
    for object in ctx.query::<&MeshInstance>().iter() {
        reader.need(&object.material, None);
    }
    reader.need_images();
    reader.take_contents();
}

struct FileReader<'a> {
    tasks: &'a Tasks,
    assets: &'a mut Assets,
    files: &'a mut MaterialFiles,
    reading: &'a mut Reading,
}

impl FileReader<'_> {
    /// Looks again at the files that changed on the disk, except those that also changed here:
    /// what the user is doing comes first.
    fn follow_disk(&mut self) {
        let current = self.assets.files_revision();
        if std::mem::replace(&mut self.reading.files, current) == current {
            return;
        }
        let known: Vec<_> = self.files.paths().map(str::to_owned).collect();
        for path in known {
            if !self.files.is_changed(self.assets, &path) {
                self.start(&path, None);
            }
        }
    }

    /// Reads a file for the first time. `image` tells how a material uses it.
    fn need(&mut self, path: &str, image: Option<ImageUse>) {
        let is_file = match image {
            Some(_) => is_image_file(path),
            None => is_material_file(path),
        };
        if is_file && self.files.state(path).is_none() {
            self.files.start_reading(path);
            self.start(path, image);
        }
    }

    /// Those that the user gave to a material since it was read.
    fn need_images(&mut self) {
        let materials = self.files.paths().filter(|path| is_material_file(path));
        let materials = materials.filter_map(|path| self.assets.get::<Material>(path));
        let images = materials.flat_map(|material| image_paths(&material.images));
        let images: Vec<_> = images.map(str::to_owned).collect();
        for image in images {
            self.need(&image, Some(ImageUse::default()));
        }
    }

    fn start(&mut self, path: &str, image: Option<ImageUse>) {
        let (folder, file) = (self.assets.folder.clone(), path.to_owned());
        let reader = Reader {
            task: self.tasks.start(move || read(folder, &file, image)),
            asset: self.revision(path),
        };
        self.reading.tasks.insert(path.to_owned(), reader);
    }

    fn revision(&self, path: &str) -> Option<u64> {
        let material = self.assets.get_with_revision::<Material>(path);
        let image = self.assets.get_with_revision::<Image>(path);
        material.map(|it| it.1).or(image.map(|it| it.1))
    }

    fn take_contents(&mut self) {
        let mut done = Vec::new();
        self.reading.tasks.retain(|path, reader| {
            let result = reader.task.take();
            let is_done = result.is_some();
            done.extend(result.map(|result| (path.clone(), reader.asset, result)));
            !is_done
        });
        for (path, asset, result) in done {
            // The user changed it, or gave it up, since the reading started.
            if self.revision(&path) != asset || self.files.state(&path).is_none() {
                continue;
            }
            match result.unwrap_or_else(Err) {
                Ok(content) => self.take(&path, content),
                // What was read before is still good.
                Err(_) if asset.is_some() => {}
                Err(error) => self.files.fail(&path, error),
            }
        }
    }

    fn take(&mut self, path: &str, content: Content) {
        match content {
            Content::Material(digest, file) => {
                if !self.files.has_digest(path, digest) {
                    self.assets.insert(path, file.material());
                    self.mark_read(path, digest);
                }
                for (image, wrap, filter) in file.images() {
                    self.need(image, Some(ImageUse { wrap, filter }));
                }
            }
            Content::Image(digest, mut image) => {
                if self.files.has_digest(path, digest) {
                    return;
                }
                // Read again without its material, it is still used in the same way.
                if let Some(old) = self.assets.get::<Image>(path) {
                    (image.wrap, image.filter) = (old.wrap, old.filter);
                }
                self.assets.insert(path, image);
                self.mark_read(path, digest);
            }
        }
    }

    fn mark_read(&mut self, path: &str, digest: u64) {
        let revision = self.revision(path).expect("it was just added");
        self.files.set_read(path, digest, revision);
    }
}
