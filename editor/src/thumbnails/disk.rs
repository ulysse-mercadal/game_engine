use super::SIDE;
use crate::project_files;
use image::{ImageFormat, RgbaImage};
use sha2::{Digest, Sha256};
use std::env::consts::DLL_EXTENSION;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

/// To change when the editor draws the same files in another way.
const VERSION: u32 = 1;
/// Pictures that were not shown for this long are removed.
const KEPT_TIME: Duration = Duration::from_secs(60 * 24 * 3600);
/// Letters in the name of a picture.
const NAME_LENGTH: usize = 64;

/// Where the pictures are kept, and what changes all of them.
#[derive(Clone)]
pub struct Folder {
    /// The pictures there can be deleted at any time.
    pub path: PathBuf,
    /// The one of the project, for its shaders.
    pub assets: PathBuf,
    /// The plugins, which draw.
    pub libraries: PathBuf,
}

/// How everything is drawn for now.
pub struct Look {
    folder: Folder,
    pipeline: String,
    /// Read once, by the first thread that needs it.
    code: OnceLock<String>,
}

/// Where a picture is kept.
pub struct Kept(PathBuf);

/// A text that changes with some files. `None` if one of them cannot be read.
///
/// # Arguments
///
/// * `files` - The files.
pub fn stamp(files: &[PathBuf]) -> Option<String> {
    let mut state = Sha256::new();
    for path in files {
        let content = path.metadata().ok()?;
        let modified = content.modified().ok()?;
        let path = path.canonicalize().ok()?;
        state.update(format!("{path:?} {} {modified:?}\n", content.len()));
    }
    Some(to_hex(state))
}

/// What was computed, as a text.
///
/// # Arguments
///
/// * `state` - What was computed.
fn to_hex(state: Sha256) -> String {
    let bytes = state.finalize();
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Folder {
    /// Removes the pictures that were not used for a long time.
    pub fn remove_old(&self) {
        let files = std::fs::read_dir(&self.path).into_iter().flatten();
        for file in files.flatten().filter(|file| is_picture(&file.path())) {
            let modified = file.metadata().and_then(|it| it.modified());
            let age = modified.map(|it| it.elapsed().unwrap_or_default());
            if age.is_ok_and(|age| age > KEPT_TIME) {
                _ = std::fs::remove_file(file.path());
            }
        }
    }

    /// The shaders and the plugins.
    fn code(&self) -> Vec<PathBuf> {
        let assets = project_files::all(&self.assets).into_iter();
        let shaders = assets.filter(|path| path.extension().is_some_and(|it| it == "wgsl"));
        let shaders = shaders.map(|path| self.assets.join(path));
        let libraries = std::fs::read_dir(&self.libraries).into_iter().flatten();
        let libraries = libraries.flatten().map(|file| file.path());
        let is_library = |path: &PathBuf| path.extension().is_some_and(|it| it == DLL_EXTENSION);
        let mut code: Vec<_> = shaders.chain(libraries.filter(is_library)).collect();
        code.sort();
        code
    }
}

/// Whether a file is one of the pictures. Whatever else is in the folder is not
/// touched.
///
/// # Arguments
///
/// * `path` - The file.
fn is_picture(path: &Path) -> bool {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    name.len() == NAME_LENGTH && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl Look {
    /// What makes the pictures look as they do.
    ///
    /// # Arguments
    ///
    /// * `folder` - Where the pictures are.
    /// * `pipeline` - The text of the pipeline that draws them.
    pub fn new(folder: Folder, pipeline: String) -> Self {
        Self {
            folder,
            pipeline,
            code: OnceLock::new(),
        }
    }

    /// The place of the picture of files that have this stamp.
    ///
    /// # Arguments
    ///
    /// * `stamp` - The stamp.
    pub fn place(&self, stamp: &str) -> Kept {
        let read = || stamp_of_code(&self.folder);
        let code = self.code.get_or_init(read);
        let mut state = Sha256::new();
        state.update(format!("{VERSION} {SIDE} {stamp} {code} {}", self.pipeline));
        Kept(self.folder.path.join(to_hex(state) + ".png"))
    }
}

/// A text that changes with the code that draws.
///
/// # Arguments
///
/// * `folder` - Tells where the shaders and the plugins are.
fn stamp_of_code(folder: &Folder) -> String {
    stamp(&folder.code()).unwrap_or_default()
}

impl Kept {
    /// The picture, if there is one. It counts as used today, so it is kept longer.
    pub fn read(&self) -> Option<RgbaImage> {
        let image = image::open(&self.0).ok()?.into_rgba8();
        let file = File::options().append(true).open(&self.0);
        _ = file.and_then(|file| file.set_modified(SystemTime::now()));
        Some(image).filter(|image| image.dimensions() == (SIDE, SIDE))
    }

    /// Writes the picture. Without room on the disk, it is only drawn again the next
    /// time.
    ///
    /// # Arguments
    ///
    /// * `image` - The picture.
    pub fn write(&self, image: &RgbaImage) {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let draft = format!("{}-{count}", std::process::id());
        let draft = self.0.with_extension(draft);
        let folder = self.0.parent().unwrap_or(Path::new(""));
        let written = std::fs::create_dir_all(folder).is_ok()
            && image.save_with_format(&draft, ImageFormat::Png).is_ok()
            && std::fs::rename(&draft, &self.0).is_ok();
        if !written {
            _ = std::fs::remove_file(&draft);
        }
    }
}
