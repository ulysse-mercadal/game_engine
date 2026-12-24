use editor_api::egui::Context;
use engine_api::ecs::Resource;
use std::collections::HashMap;
use std::fs::DirEntry;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// How often to look at the disk, while something shows the files.
const PERIOD: Duration = Duration::from_secs(2);

/// The files of the project, for the panels that show some. It is in the session.
#[derive(Resource, Debug, Default)]
#[resource(id = "asset.files")]
pub struct AssetFiles {
    folder: PathBuf,
    current: Option<Arc<Listing>>,
    /// Filled by another thread, since a disk can be slow.
    next: Option<Arc<OnceLock<Listing>>>,
    /// When it ended.
    last_read: Option<Instant>,
}

/// What is in the folder of the assets. Paths start from there, with `/` between names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Sorted, without the folder of the assets itself.
    pub folders: Vec<String>,
    /// Sorted.
    pub files: Vec<String>,
    /// The folders directly in each one that has some.
    inside: HashMap<String, Vec<String>>,
}

impl AssetFiles {
    /// To call at each frame that needs the files. `folder` is the one of the assets.
    /// `None` until it is read for the first time.
    pub fn update(&mut self, folder: &Path, ctx: &Context) -> Option<Arc<Listing>> {
        if self.folder != folder {
            *self = Self {
                folder: folder.to_owned(),
                ..Self::default()
            };
        }
        if let Some(new) = self.next.as_ref().and_then(|next| next.get()) {
            // Those who compare pointers see that nothing changed.
            if self.current.as_deref() != Some(new) {
                self.current = Some(Arc::new(new.clone()));
            }
            self.next = None;
            self.last_read = Some(Instant::now());
        }
        let is_recent = |last: Instant| last.elapsed() < PERIOD;
        if self.next.is_none() && !self.last_read.is_some_and(is_recent) {
            self.read(ctx);
        }
        ctx.request_repaint_after(PERIOD);
        self.current.clone()
    }

    /// Looks at the disk again without waiting, after a change.
    pub fn refresh(&mut self) {
        self.next = None;
        self.last_read = None;
    }

    fn read(&mut self, ctx: &Context) {
        let next = Arc::new(OnceLock::new());
        self.next = Some(next.clone());
        let (folder, ctx) = (self.folder.clone(), ctx.clone());
        std::thread::spawn(move || {
            _ = next.set(Listing::read(&folder));
            ctx.request_repaint();
        });
    }
}

impl Listing {
    /// Hidden files are left out.
    pub fn read(folder: &Path) -> Self {
        let mut listing = Self::default();
        if let Ok(place) = folder.canonicalize() {
            listing.read_folder("", &mut vec![place]);
        }
        listing.folders.sort_by_cached_key(|path| sort_key(path));
        listing.files.sort_by_cached_key(|path| sort_key(path));
        for folder in &listing.folders {
            let inside = listing.inside.entry(parent_of(folder).to_owned());
            inside.or_default().push(folder.clone());
        }
        listing
    }

    /// `places` are where the folder and those it is in really are.
    fn read_folder(&mut self, folder: &str, places: &mut Vec<PathBuf>) {
        let Some(entries) = places.last().map(|place| entries(place)) else {
            return;
        };
        for (name, place) in entries {
            let path = join(folder, &name);
            if place.is_file() {
                self.files.push(path);
            } else if place.is_dir() && !places.contains(&place) {
                places.push(place);
                self.read_folder(&path, places);
                places.pop();
                self.folders.push(path);
            }
        }
    }

    /// The folders directly in another one. The one of the assets is empty.
    pub fn folders_in(&self, parent: &str) -> &[String] {
        self.inside.get(parent).map_or(&[], Vec::as_slice)
    }

    pub fn has_folder(&self, folder: &str) -> bool {
        folder.is_empty() || self.folders.iter().any(|it| it == folder)
    }

    pub fn has_file(&self, file: &str) -> bool {
        self.files.iter().any(|it| it == file)
    }
}

/// Names of what a folder contains, with where it really is. A link can lead back to a
/// folder that it is in.
fn entries(folder: &Path) -> Vec<(String, PathBuf)> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let describe = |entry: DirEntry| {
        // Scenes cannot refer to a name that is not a text.
        let name = entry.file_name().into_string().ok()?;
        let place = match entry.file_type().ok()?.is_symlink() {
            true => entry.path().canonicalize().ok()?,
            false => entry.path(),
        };
        (!name.starts_with('.')).then_some((name, place))
    };
    entries.filter_map(describe).collect()
}

/// A folder comes right before what it contains, and case does not matter.
fn sort_key(path: &str) -> Vec<(String, String)> {
    let names = path.split('/');
    names
        .map(|name| (name.to_lowercase(), name.to_owned()))
        .collect()
}

fn join(folder: &str, name: &str) -> String {
    match folder {
        "" => name.to_owned(),
        _ => format!("{folder}/{name}"),
    }
}

/// Folder of a path, empty for the one of the assets.
pub fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// Last part of a path.
pub fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_found_except_what_is_hidden() {
        let folder = tempfile::tempdir().unwrap();
        for path in ["decor/yard", "Decor-old", ".git", "empty"] {
            std::fs::create_dir_all(folder.path().join(path)).unwrap();
        }
        for path in [
            "decor/yard/b.gltf",
            "decor/A.png",
            "decor/yard/.b.tmp",
            ".git/x",
        ] {
            std::fs::write(folder.path().join(path), "").unwrap();
        }
        let listing = Listing::read(folder.path());
        assert_eq!(
            listing.folders,
            ["decor", "decor/yard", "Decor-old", "empty"]
        );
        assert_eq!(listing.files, ["decor/A.png", "decor/yard/b.gltf"]);
        assert_eq!(listing.folders_in(""), ["decor", "Decor-old", "empty"]);
        assert!(listing.folders_in("empty").is_empty());
        assert!(listing.has_folder("") && !listing.has_folder("yard"));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_followed_but_not_in_circles() {
        let folder = tempfile::tempdir().unwrap();
        let [project, shared] = ["project", "shared"].map(|name| folder.path().join(name));
        for folder in [&project, &shared] {
            std::fs::create_dir(folder).unwrap();
        }
        std::fs::write(shared.join("a.png"), "").unwrap();
        std::os::unix::fs::symlink(&shared, project.join("library")).unwrap();
        std::os::unix::fs::symlink(&project, shared.join("back")).unwrap();
        let listing = Listing::read(&project);
        assert_eq!(listing.folders, ["library"]);
        assert_eq!(listing.files, ["library/a.png"]);
    }

    #[test]
    fn a_folder_that_is_missing_is_empty() {
        let listing = Listing::read(Path::new("/nowhere/at/all"));
        assert_eq!(listing, Listing::default());
    }
}
