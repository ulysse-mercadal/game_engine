use image::{ImageFormat, RgbaImage};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// To change when the same files give other pictures.
const VERSION: u32 = 1;
/// Pictures that were not shown for this long are removed.
const KEPT_TIME: Duration = Duration::from_secs(60 * 24 * 3600);

/// The folder of the pictures. It can be deleted at any time.
#[derive(Clone)]
pub struct Folder {
    pub path: PathBuf,
    /// The pipeline of the project, since it changes how everything looks.
    pub pipeline: PathBuf,
}

/// Where a picture is kept.
pub struct Kept(PathBuf);

impl Folder {
    /// The place of a picture, for these files as they are now. `None` if one of them cannot
    /// be read.
    pub fn place(&self, files: &[PathBuf], side: u32) -> Option<Kept> {
        let mut state = Sha256::new();
        state.update(format!("{VERSION} {side}"));
        for path in files.iter().chain([&self.pipeline]) {
            let content = path.metadata().ok()?;
            let modified = content.modified().ok()?;
            let modified = modified.duration_since(SystemTime::UNIX_EPOCH).ok()?;
            let path = path.canonicalize().ok()?;
            state.update(format!("\0{path:?} {} {modified:?}", content.len()));
        }
        let name = state.finalize();
        let name: String = name.iter().map(|byte| format!("{byte:02x}")).collect();
        Some(Kept(self.path.join(name + ".png")))
    }

    pub fn remove_old(&self) {
        let files = std::fs::read_dir(&self.path).into_iter().flatten();
        for file in files.flatten() {
            let modified = file.metadata().and_then(|it| it.modified());
            let age = modified.map(|it| it.elapsed().unwrap_or_default());
            if age.is_ok_and(|age| age > KEPT_TIME) {
                _ = std::fs::remove_file(file.path());
            }
        }
    }
}

impl Kept {
    pub fn read(&self, side: u32) -> Option<RgbaImage> {
        let image = image::open(&self.0).ok()?.into_rgba8();
        // It was used today.
        let file = File::options().append(true).open(&self.0);
        _ = file.and_then(|file| file.set_modified(SystemTime::now()));
        Some(image).filter(|image| image.dimensions() == (side, side))
    }

    /// Without room on the disk, it is only drawn again the next time.
    pub fn write(&self, image: &RgbaImage) {
        let draft = self.0.with_extension(std::process::id().to_string());
        let folder = self.0.parent().unwrap_or(Path::new(""));
        let written = std::fs::create_dir_all(folder).is_ok()
            && image.save_with_format(&draft, ImageFormat::Png).is_ok()
            && std::fs::rename(&draft, &self.0).is_ok();
        if !written {
            _ = std::fs::remove_file(&draft);
        }
    }
}
