use crate::{MaterialFile, encode_image, is_material_file};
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
}

#[derive(Clone, Debug, Default)]
struct File {
    state: FileState,
    /// Of what was last read from the disk or written there. `None` for a file that was never
    /// saved.
    on_disk: Option<u64>,
    /// Revision of the asset that is the same as the file.
    saved: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FileState {
    #[default]
    Ready,
    Reading,
    /// With the reason.
    Failed(String),
}

/// Tells whether two contents are the same.
pub fn digest(content: &[u8]) -> u64 {
    // The FNV-1a hash.
    content.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl MaterialFiles {
    pub fn state(&self, path: &str) -> Option<&FileState> {
        self.files.get(path).map(|file| &file.state)
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// Adds a file that is only in memory, unless it is already known.
    pub fn add(&mut self, path: &str) {
        let file = self.files.entry(path.to_owned()).or_default();
        file.state = FileState::Ready;
    }

    pub fn forget(&mut self, path: &str) {
        self.files.remove(path);
    }

    pub fn start_reading(&mut self, path: &str) {
        self.files.entry(path.to_owned()).or_default().state = FileState::Reading;
    }

    pub fn fail(&mut self, path: &str, error: String) {
        self.files.entry(path.to_owned()).or_default().state = FileState::Failed(error);
    }

    /// Tells that the asset with this revision is what the disk has.
    pub fn set_read(&mut self, path: &str, digest: u64, revision: u64) {
        let file = File {
            state: FileState::Ready,
            on_disk: Some(digest),
            saved: Some(revision),
        };
        self.files.insert(path.to_owned(), file);
    }

    /// Whether the disk had this content the last time.
    pub fn has_digest(&self, path: &str, digest: u64) -> bool {
        self.files.get(path).and_then(|file| file.on_disk) == Some(digest)
    }

    /// Whether the asset is not the same as its file.
    pub fn is_changed(&self, assets: &Assets, path: &str) -> bool {
        let Some(file) = self.files.get(path) else {
            return false;
        };
        let current = revision(assets, path);
        current.is_some() && file.saved != current
    }

    /// What to write for the disk to be the same as the memory.
    pub fn changed(&self, assets: &Assets) -> Result<Vec<(String, Vec<u8>)>, String> {
        let changed = self.paths().filter(|path| self.is_changed(assets, path));
        let mut contents = Vec::new();
        for path in changed {
            let Some(content) = encode(assets, path)? else {
                continue;
            };
            if !self.has_digest(path, digest(&content)) {
                contents.push((path.to_owned(), content));
            }
        }
        Ok(contents)
    }

    /// Tells that what [`changed`](Self::changed) gave was written.
    pub fn mark_saved<'a>(
        &mut self,
        assets: &Assets,
        written: impl IntoIterator<Item = (&'a str, &'a [u8])>,
    ) {
        for (path, content) in written {
            if let (Some(file), Some(revision)) = (self.files.get_mut(path), revision(assets, path))
            {
                file.on_disk = Some(digest(content));
                file.saved = Some(revision);
            }
        }
    }

    /// Forgets the files that are not as on the disk, with their assets. They are read again
    /// when something needs them.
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

fn revision(assets: &Assets, path: &str) -> Option<u64> {
    match is_material_file(path) {
        true => Some(assets.get_with_revision::<Material>(path)?.1),
        false => Some(assets.get_with_revision::<Image>(path)?.1),
    }
}

/// `None` if there is no such asset.
fn encode(assets: &Assets, path: &str) -> Result<Option<Vec<u8>>, String> {
    if is_material_file(path) {
        let material = assets.get::<Material>(path);
        let content = material.map(|it| MaterialFile::new(it, assets).to_bytes());
        return content.transpose();
    }
    let image = assets.get::<Image>(path);
    image.map(|image| encode_image(path, image)).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "materials/a.material";

    fn with_material(roughness: f32) -> Assets {
        let mut assets = Assets::default();
        let material = Material {
            roughness,
            ..Material::default()
        };
        assets.insert(PATH, material);
        assets
    }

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
        // The disk already has it again.
        assets.edit(PATH, |it: &mut Material| it.roughness = 0.1);
        assert!(files.changed(&assets).unwrap().is_empty());
    }

    #[test]
    fn what_was_not_saved_can_be_forgotten() {
        let mut assets = with_material(0.1);
        let mut files = MaterialFiles::default();
        let revision = revision(&assets, PATH).unwrap();
        files.set_read(PATH, 1, revision);
        files.forget_changes(&mut assets);
        assert_eq!(files.state(PATH), Some(&FileState::Ready));
        assets.edit(PATH, |it: &mut Material| it.roughness = 0.2);
        files.forget_changes(&mut assets);
        assert_eq!(files.state(PATH), None);
        assert!(assets.get::<Material>(PATH).is_none());
    }
}
