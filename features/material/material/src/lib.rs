//! Reads the materials that are files of the project, and their images.

mod read;

use edit_mesh_types::{EditableMesh, StoredMesh};
use engine_api::ecs::{Access, FnSystem, Phase, Resource, SystemContext};
use engine_api::{Assets, LogicPlugin, LogicRegistrar, Manifest, Task, Tasks, export_plugin};
use material_types::{
    FileState, ImageUse, MaterialFiles, image_paths, is_image_file, is_material_file,
};
use read::{Content, read};
use scene_types::{DrawnMeshes, Image, Material, MeshInstance};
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
        registrar.component::<DrawnMeshes>();
        registrar.component::<EditableMesh>();
        registrar.resource(MaterialFiles::default());
        registrar.resource(Reading::default());
        let access = Access::new()
            .query::<&MeshInstance>()
            .query::<&DrawnMeshes>()
            .query::<&EditableMesh>()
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

/// Reads the materials that objects use, with their images, and follows their files.
///
/// # Arguments
///
/// * `ctx` - What the engine gives to a system.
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
    let own = ctx.query::<&MeshInstance>();
    let computed = ctx.query::<&DrawnMeshes>();
    let computed = computed.iter().flat_map(|meshes| &meshes.0);
    for mesh in own.iter().chain(computed) {
        if is_material_file(&mesh.material) {
            reader.need(&mesh.material);
        }
    }
    for object in ctx.query::<&EditableMesh>().iter() {
        reader.need_all(&object.path);
    }
    reader.take_contents();
    reader.need_images();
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
        self.files.refresh(self.assets);
        let known: Vec<_> = self.files.paths().map(str::to_owned).collect();
        for path in known {
            if !self.files.is_changed(self.assets, &path) {
                self.start(&path);
            }
        }
    }

    /// Reads a file for the first time.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    fn need(&mut self, path: &str) {
        if self.files.state(path).is_none() {
            self.files.start_reading(path);
            self.start(path);
        }
    }

    /// The materials of a mesh, even those that no face has yet.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The file of the mesh.
    fn need_all(&mut self, mesh: &str) {
        let mesh = self.assets.get::<StoredMesh>(mesh).map(|it| it.0.clone());
        let materials = mesh.iter().flat_map(|mesh| mesh.materials());
        for material in materials.filter(|material| is_material_file(material)) {
            self.need(material);
        }
    }

    /// Those of the materials that were just read, and those that the user gave to one since.
    fn need_images(&mut self) {
        let materials = self.files.paths().filter(|path| is_material_file(path));
        let materials = materials.filter_map(|path| self.assets.get::<Material>(path));
        let images = materials.flat_map(|material| image_paths(&material.images));
        let images = images.filter(|path| is_image_file(path));
        let images: Vec<_> = images.map(str::to_owned).collect();
        for image in images {
            self.need(&image);
        }
    }

    /// Reads a file in the background.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    fn start(&mut self, path: &str) {
        let usage = self.files.use_of(self.assets, path);
        let (folder, file) = (self.assets.folder.clone(), path.to_owned());
        let reader = Reader {
            task: self.tasks.start(move || read(folder, &file, usage)),
            asset: self.revision(path),
        };
        self.reading.tasks.insert(path.to_owned(), reader);
    }

    /// How many times an asset changed. `None` if it is not there.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    fn revision(&self, path: &str) -> Option<u64> {
        let material = self.assets.get_with_revision::<Material>(path);
        let image = self.assets.get_with_revision::<Image>(path);
        material.map(|it| it.1).or(image.map(|it| it.1))
    }

    /// Images are used before materials, which change how they are used. What the user changed or
    /// gave up since the reading started is left alone. When a file cannot be read again, what was
    /// read before is kept.
    fn take_contents(&mut self) {
        let mut done = Vec::new();
        self.reading.tasks.retain(|path, reader| {
            let result = reader.task.take();
            let is_done = result.is_some();
            done.extend(result.map(|result| (path.clone(), reader.asset, result)));
            !is_done
        });
        done.sort_by_key(|(path, ..)| is_material_file(path));
        for (path, asset, result) in done {
            if self.revision(&path) != asset || self.files.state(&path).is_none() {
                continue;
            }
            let is_first = self.files.state(&path) == Some(&FileState::Reading);
            match result.unwrap_or_else(Err) {
                Ok(content) if is_first && asset.is_some() => self.compare(&path, content),
                Ok(content) => self.take(&path, content),
                Err(_) if is_first && asset.is_some() => self.files.add(&path),
                Err(_) if asset.is_some() => {}
                Err(error) => self.files.fail(&path, error),
            }
        }
    }

    /// Keeps an asset that was there before the first reading: the user may have changed it before
    /// this plugin started again.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    /// * `content` - What the file has.
    fn compare(&mut self, path: &str, content: Content) {
        let (digest, fingerprint) = match content {
            Content::Material(digest, file) => match file.to_bytes() {
                Ok(written) => (digest, material_types::digest(&written)),
                Err(_) => return self.files.add(path),
            },
            Content::Image(digest, fingerprint, _) => (digest, fingerprint),
        };
        self.files.keep(self.assets, path, digest, fingerprint);
    }

    /// Uses what was just read. A material may have changed how an image is used since the reading
    /// started, so the last way counts. A material that was not there leaves the images of the
    /// others as they are: the user may have changed how they are used.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    /// * `content` - What the file has.
    fn take(&mut self, path: &str, content: Content) {
        match content {
            Content::Material(digest, file) => {
                if self.files.has_digest(path, digest) {
                    return;
                }
                let is_new = self.assets.get::<Material>(path).is_none();
                for (image, usage) in file.images() {
                    if !is_new || !self.is_used(image) {
                        self.use_image(image, usage);
                    }
                }
                self.assets.insert(path, file.material());
                self.files.set_read(self.assets, path, digest, None);
            }
            Content::Image(digest, fingerprint, mut image) => {
                if self.files.has_digest(path, digest) {
                    return;
                }
                let ImageUse { wrap, filter } = self.files.use_of(self.assets, path);
                (image.wrap, image.filter) = (wrap, filter);
                self.assets.insert(path, image);
                let fingerprint = Some(fingerprint);
                self.files.set_read(self.assets, path, digest, fingerprint);
            }
        }
    }

    /// Whether an image is there, and a material that is there has it.
    ///
    /// # Arguments
    ///
    /// * `image` - The file of the image.
    fn is_used(&self, image: &str) -> bool {
        let materials = self.files.paths().filter(|path| is_material_file(path));
        let mut materials = materials.filter_map(|path| self.assets.get::<Material>(path));
        self.assets.get::<Image>(image).is_some()
            && materials.any(|material| image_paths(&material.images).contains(&image))
    }

    /// Follows what a material says about an image, which may already be there. This is not a
    /// change of the user, so what is being read is still good.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    /// * `usage` - How the image goes on out of its borders, and between its pixels.
    fn use_image(&mut self, path: &str, usage: ImageUse) {
        self.files.set_use(path, usage);
        let image = self.assets.get::<Image>(path);
        if let Some(image) = image.filter(|image| ImageUse::of(image) != usage) {
            let mut image = image.clone();
            (image.wrap, image.filter) = (usage.wrap, usage.filter);
            let old = self.revision(path);
            self.assets.insert(path, image);
            self.files.refresh(self.assets);
            let new = self.revision(path);
            let reader = self.reading.tasks.get_mut(path);
            if let Some(reader) = reader.filter(|reader| reader.asset == old) {
                reader.asset = new;
            }
        }
    }
}
