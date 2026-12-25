use crate::{ImageUse, MaterialFile, encode_image, image_paths, is_material_file};
use engine_api::Assets;
use engine_api::ecs::Resource;
use scene_types::{Image, Material};
use std::collections::BTreeMap;

/// The files that materials use, by path. Their content is in the assets, under the same
/// name.
#[derive(Resource, Clone, Debug, Default)]
#[resource(id = "material.files")]
pub struct MaterialFiles {
    files: BTreeMap<String, File>,
    /// What materials say about their images, until these are read.
    uses: BTreeMap<String, ImageUse>,
}

#[derive(Clone, Debug, Default)]
struct File {
    state: FileState,
    /// Of what was last read from the disk or written there. `None` for a file that was never
    /// saved.
    on_disk: Option<u64>,
    /// Revision of the asset that is the same as the file.
    saved: Option<u64>,
    /// See [`fingerprint`] for this asset. Another program may have written the same thing with
    /// other bytes.
    fingerprint: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FileState {
    #[default]
    Ready,
    Reading,
    /// With the reason.
    Failed(String),
}

/// Tells whether two contents are the same. This is the FNV-1a hash.
///
/// # Arguments
///
/// * `content` - The bytes of a file.
pub fn digest(content: &[u8]) -> u64 {
    content.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The same for two images with the same pixels, whatever their files.
///
/// # Arguments
///
/// * `image` - The image.
pub fn fingerprint(image: &Image) -> u64 {
    let [width, height] = image.size().map(u64::from);
    bytes_hash(image.pixels()) ^ (width << 32 | height)
}

/// The same hash as [`digest`], but with 8 bytes at a time.
///
/// # Arguments
///
/// * `bytes` - What may be long.
pub(crate) fn bytes_hash(bytes: &[u8]) -> u64 {
    let (groups, end) = bytes.as_chunks::<8>();
    let groups = groups.iter().map(|group| u64::from_le_bytes(*group));
    groups.fold(digest(end), |hash, group| {
        (hash ^ group)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(29)
    })
}

impl MaterialFiles {
    /// What is known of a file. `None` if nothing needs it.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    pub fn state(&self, path: &str) -> Option<&FileState> {
        self.files.get(path).map(|file| &file.state)
    }

    /// The files that are known.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// Adds a file that is only in memory, unless it is already known.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    pub fn add(&mut self, path: &str) {
        let file = self.files.entry(path.to_owned()).or_default();
        file.state = FileState::Ready;
    }

    /// Forgets a file that nothing needs.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    pub fn forget(&mut self, path: &str) {
        self.files.remove(path);
    }

    /// Tells that a file is being read.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    pub fn start_reading(&mut self, path: &str) {
        self.files.entry(path.to_owned()).or_default().state = FileState::Reading;
    }

    /// Tells that a file cannot be read.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    /// * `error` - Why, for the user.
    pub fn fail(&mut self, path: &str, error: String) {
        self.files.entry(path.to_owned()).or_default().state = FileState::Failed(error);
    }

    /// Tells that an asset is what the disk has.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `path` - The file, from the folder of the project.
    /// * `digest` - The [`digest`] of the file.
    /// * `fingerprint` - The [`fingerprint`] of the image, if it is one.
    pub fn set_read(&mut self, assets: &Assets, path: &str, digest: u64, fingerprint: Option<u64>) {
        let file = File {
            state: FileState::Ready,
            on_disk: Some(digest),
            saved: revision(assets, path),
            fingerprint: fingerprint.or_else(|| self.fingerprint(assets, path)),
        };
        self.files.insert(path.to_owned(), file);
    }

    /// Tells what the disk has for an asset that was there before its file was read. It stays, and
    /// is saved if it is not the same.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `path` - The file, from the folder of the project.
    /// * `digest` - The [`digest`] of the file.
    /// * `fingerprint` - The [`fingerprint`] of the image, or the [`digest`] of the material once
    ///   it is written again.
    pub fn keep(&mut self, assets: &Assets, path: &str, digest: u64, fingerprint: u64) {
        let file = File {
            state: FileState::Ready,
            on_disk: Some(digest),
            saved: None,
            fingerprint: Some(fingerprint),
        };
        self.files.insert(path.to_owned(), file);
        self.refresh(assets);
    }

    /// Remembers how an image is used until it is read.
    ///
    /// # Arguments
    ///
    /// * `image` - The file of the image.
    /// * `usage` - How it goes on out of its borders, and between its pixels.
    pub fn set_use(&mut self, image: &str, usage: ImageUse) {
        self.uses.insert(image.to_owned(), usage);
    }

    /// How an image is used, whether it is read or not.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `image` - The file of the image.
    pub fn use_of(&self, assets: &Assets, image: &str) -> ImageUse {
        let known = || self.uses.get(image).copied().unwrap_or_default();
        assets.get(image).map_or_else(known, ImageUse::of)
    }

    /// Whether the disk had this content the last time.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    /// * `digest` - The [`digest`] of the content.
    pub fn has_digest(&self, path: &str, digest: u64) -> bool {
        self.files.get(path).and_then(|file| file.on_disk) == Some(digest)
    }

    /// Forgets the changes that were taken back: the asset is the same as its file again.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    pub fn refresh(&mut self, assets: &Assets) {
        let paths = self.paths().filter(|path| self.is_changed(assets, path));
        let same = paths.filter(|path| self.is_same(assets, path));
        let same: Vec<_> = same.map(str::to_owned).collect();
        for path in same {
            if let Some(file) = self.files.get_mut(&path) {
                file.saved = revision(assets, &path);
            }
        }
    }

    /// Whether an asset is the same as its file.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `path` - The file, from the folder of the project.
    fn is_same(&self, assets: &Assets, path: &str) -> bool {
        let known = self.files.get(path).and_then(|file| file.fingerprint);
        known.is_some() && known == self.fingerprint(assets, path)
    }

    /// The [`fingerprint`] of an image that is loaded.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `path` - The file, from the folder of the project.
    fn fingerprint(&self, assets: &Assets, path: &str) -> Option<u64> {
        match is_material_file(path) {
            true => Some(digest(&self.encode(assets, path).ok()??)),
            false => Some(fingerprint(assets.get(path)?)),
        }
    }

    /// Whether the asset may not be the same as its file, see [`refresh`](Self::refresh).
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `path` - The file, from the folder of the project.
    pub fn is_changed(&self, assets: &Assets, path: &str) -> bool {
        let Some(file) = self.files.get(path) else {
            return false;
        };
        let current = revision(assets, path);
        current.is_some() && file.saved != current
    }

    /// What to write for the disk to be the same as the memory.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    ///
    /// # Errors
    ///
    /// Fails if an image cannot be written in the format of its name.
    pub fn changed(&self, assets: &Assets) -> Result<Vec<(String, Vec<u8>)>, String> {
        let changed = self.paths().filter(|path| self.is_changed(assets, path));
        let mut contents = Vec::new();
        for path in changed.filter(|path| !self.is_same(assets, path)) {
            if let Some(content) = self.encode(assets, path)? {
                contents.push((path.to_owned(), content));
            }
        }
        Ok(contents)
    }

    /// The content of the file of an asset. `None` if there is no such asset.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `path` - The file, from the folder of the project.
    fn encode(&self, assets: &Assets, path: &str) -> Result<Option<Vec<u8>>, String> {
        if is_material_file(path) {
            let material = assets.get::<Material>(path);
            let find = |image: &str| self.use_of(assets, image);
            let content = material.map(|it| MaterialFile::new(it, find).to_bytes());
            return content.transpose();
        }
        let image = assets.get::<Image>(path);
        image.map(|image| encode_image(path, image)).transpose()
    }

    /// Tells that what [`changed`](Self::changed) gave was written. The others are as on the disk.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    /// * `written` - The path and the content of each file.
    pub fn mark_saved<'a>(
        &mut self,
        assets: &Assets,
        written: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) {
        for (path, content) in written {
            if !self.files.contains_key(path) {
                continue;
            }
            self.set_read(assets, path, digest(content), None);
            for name in images_of(assets, path) {
                self.set_use(name, self.use_of(assets, name));
            }
        }
        self.refresh(assets);
    }

    /// Forgets the files that are not as on the disk, with their assets. They are read again
    /// when something needs them.
    ///
    /// # Arguments
    ///
    /// * `assets` - The files of the project that are loaded.
    pub fn forget_changes(&mut self, assets: &mut Assets) {
        let changed = self.paths().filter(|path| self.is_changed(assets, path));
        let changed: Vec<_> = changed.map(str::to_owned).collect();
        for path in &changed {
            self.forget(path);
            match is_material_file(path) {
                true => assets.remove::<Material>(path),
                false => assets.remove::<Image>(path),
            };
        }
    }
}

/// How many times an asset changed. `None` if it is not there.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `path` - The file, from the folder of the project.
fn revision(assets: &Assets, path: &str) -> Option<u64> {
    match is_material_file(path) {
        true => Some(assets.get_with_revision::<Material>(path)?.1),
        false => Some(assets.get_with_revision::<Image>(path)?.1),
    }
}

/// The images of a material, or nothing for another asset.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `path` - The file, from the folder of the project.
fn images_of<'a>(assets: &'a Assets, path: &str) -> Vec<&'a str> {
    let material = assets.get::<Material>(path);
    material.map_or_else(Vec::new, |material| image_paths(&material.images))
}

#[cfg(test)]
mod tests {
    use super::*;
    use scene_types::{Area, Wrap};

    const PATH: &str = "materials/a.material";

    /// Assets with a single material.
    ///
    /// # Arguments
    ///
    /// * `roughness` - From 0 to 1.
    fn with_material(roughness: f32) -> Assets {
        let mut assets = Assets::default();
        let material = Material {
            roughness,
            ..Material::default()
        };
        assets.insert(PATH, material);
        assets
    }

    /// A value that is put back is not a change.
    #[test]
    fn only_what_changed_is_written() {
        let mut assets = with_material(0.1);
        let mut files = MaterialFiles::default();
        assert!(
            files.changed(&assets).unwrap().is_empty(),
            "it is not known"
        );
        files.add(PATH);
        let written = files.changed(&assets).unwrap();
        assert_eq!(written.len(), 1);
        files.mark_saved(&assets, written.iter().map(|(path, it)| (&**path, &**it)));
        assert!(files.changed(&assets).unwrap().is_empty());
        assets.edit(PATH, |it: &mut Material| it.roughness = 0.2);
        assert!(files.is_changed(&assets, PATH));
        assert_eq!(files.changed(&assets).unwrap().len(), 1);
        assets.edit(PATH, |it: &mut Material| it.roughness = 0.1);
        assert!(files.changed(&assets).unwrap().is_empty());
    }

    /// Another program writes other bytes for the same pixels.
    #[test]
    fn an_image_that_is_as_before_is_not_written() {
        let mut assets = Assets::default();
        let image = Image::filled([2, 1], [0; 4]).unwrap();
        assets.insert("a.jpg", image);
        let mut files = MaterialFiles::default();
        files.set_read(&assets, "a.jpg", 1, None);
        let area = Area {
            min: [0, 0],
            size: [1, 1],
        };
        let mut paint = |value| {
            let change = |it: &mut Image| it.replace(area, &[value; 4]).unwrap();
            assets.edit("a.jpg", change).unwrap();
            files.refresh(&assets);
            (
                files.changed(&assets).unwrap().len(),
                files.is_changed(&assets, "a.jpg"),
            )
        };
        assert_eq!(paint(9), (1, true));
        assert_eq!(paint(0), (0, false));
    }

    #[test]
    fn the_use_of_an_image_is_kept_while_it_is_not_there() {
        let mut assets = with_material(0.1);
        assets.edit(PATH, |it: &mut Material| {
            it.images.color = Some("a.png".to_owned())
        });
        let mut files = MaterialFiles::default();
        let usage = ImageUse {
            wrap: [Wrap::Clamp; 2],
            ..ImageUse::default()
        };
        files.set_use("a.png", usage);
        files.add(PATH);
        let written = files.changed(&assets).unwrap();
        let file = MaterialFile::parse(&written[0].1).unwrap();
        assert_eq!(file.images().next(), Some(("a.png", usage)));
    }

    /// The image is read again without its material, which did not change since.
    #[test]
    fn a_saved_use_of_an_image_outlives_the_image() {
        let mut assets = with_material(0.1);
        assets.edit(PATH, |it: &mut Material| {
            it.images.color = Some("a.png".to_owned())
        });
        let usage = ImageUse {
            wrap: [Wrap::Clamp; 2],
            ..ImageUse::default()
        };
        let mut image = Image::filled([1, 1], [0; 4]).unwrap();
        image.wrap = usage.wrap;
        assets.insert("a.png", image);
        let mut files = MaterialFiles::default();
        files.set_use("a.png", ImageUse::default());
        files.add(PATH);
        files.add("a.png");
        let written = files.changed(&assets).unwrap();
        files.mark_saved(&assets, written.iter().map(|(path, it)| (&**path, &**it)));
        assets.remove::<Image>("a.png");
        assert_eq!(files.use_of(&assets, "a.png"), usage);
    }

    #[test]
    fn what_was_not_saved_can_be_forgotten() {
        let mut assets = with_material(0.1);
        let mut files = MaterialFiles::default();
        files.set_read(&assets, PATH, 1, None);
        files.forget_changes(&mut assets);
        assert_eq!(files.state(PATH), Some(&FileState::Ready));
        assets.edit(PATH, |it: &mut Material| it.roughness = 0.2);
        files.forget_changes(&mut assets);
        assert_eq!(files.state(PATH), None);
        assert!(assets.get::<Material>(PATH).is_none());
    }
}
