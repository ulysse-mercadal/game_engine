//! The project that comes with an installed engine, which opens when no other one is given.

use crate::ProjectError;
use std::env::{current_exe, home_dir, var_os};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// Opened when the engine runs from its sources.
const SOURCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
/// Name of the project, both where it is installed and where the user changes it.
const NAME: &str = "first_game";
/// Where the project keeps its files as they were installed. The editor does not show it.
const ORIGINALS: &str = ".installed";

/// The folder of the project to open when no other one is given.
///
/// The user may not write where the engine is installed, so they get their own copy.
///
/// # Errors
///
/// Fails if the copy cannot be written.
pub fn default_project() -> Result<PathBuf, ProjectError> {
    let Some(installed) = installed() else {
        return Ok(SOURCES.into());
    };
    let Some(data) = user_data() else {
        return Err(ProjectError::new(&installed, "the user has no folder"));
    };
    let copy = data.join("game_engine").join(NAME);
    update(&installed, &copy).map_err(|error| ProjectError::new(&copy, error))?;
    Ok(copy)
}

/// The project that was installed with this program, if it was. macOS only wants code beside
/// the program.
fn installed() -> Option<PathBuf> {
    let program = current_exe().ok()?;
    let folder = program.parent()?;
    let places = [folder.join(NAME), folder.join("../Resources").join(NAME)];
    places.into_iter().find(|place| place.is_dir())
}

/// Where the system wants the files of the user that programs manage.
fn user_data() -> Option<PathBuf> {
    let folder = |name| {
        var_os(name)
            .map(PathBuf::from)
            .filter(|it| it.is_absolute())
    };
    let home = |inside| home_dir().map(|home| home.join(inside));
    if cfg!(windows) {
        folder("APPDATA")
    } else if cfg!(target_os = "macos") {
        home("Library/Application Support")
    } else {
        folder("XDG_DATA_HOME").or_else(|| home(".local/share"))
    }
}

/// Brings the copy of the user to the version that is installed. What they changed or removed
/// stays as they left it.
///
/// # Arguments
///
/// * `installed` - The project that comes with the engine.
/// * `copy` - The one of the user. It is created if it does not exist.
fn update(installed: &Path, copy: &Path) -> io::Result<()> {
    let originals = copy.join(ORIGINALS);
    for path in files(installed, Path::new(""))? {
        let new = fs::read(installed.join(&path))?;
        let original = read_if_any(&originals.join(&path))?;
        if original.as_ref() == Some(&new) {
            continue;
        }
        if read_if_any(&copy.join(&path))? == original {
            write(&copy.join(&path), &new)?;
        }
        write(&originals.join(&path), &new)?;
    }
    Ok(())
}

/// Every file of a folder and of those inside, by their path from the first one.
///
/// # Arguments
///
/// * `root` - The first folder.
/// * `inside` - The folder to list, from the first one.
fn files(root: &Path, inside: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(root.join(inside))? {
        let entry = entry?;
        let path = inside.join(entry.file_name());
        match entry.file_type()?.is_dir() {
            true => found.extend(files(root, &path)?),
            false => found.push(path),
        }
    }
    Ok(found)
}

/// Reads a file, or returns `None` if it does not exist.
///
/// # Arguments
///
/// * `path` - Path of the file.
fn read_if_any(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes a file, and creates its folder if needed. If this stops halfway, the file stays as it
/// was: a part of the new one would look like a change of the user.
///
/// # Arguments
///
/// * `path` - Path of the file.
/// * `content` - What to write.
fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = path.with_added_extension("new");
    fs::write(&draft, content)?;
    fs::rename(draft, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_leaves_what_the_user_changed() {
        let folder = tempfile::tempdir().unwrap();
        let installed = folder.path().join("installed");
        let copy = folder.path().join("copy");
        let install = |path: &str, text: &str| write(&installed.join(path), text.as_bytes());
        let read = |path: &str| fs::read_to_string(copy.join(path)).ok();

        for path in ["project.json", "scenes/start.scene", "models/cube.gltf"] {
            install(path, "first").unwrap();
        }
        update(&installed, &copy).unwrap();
        assert_eq!(read("scenes/start.scene").as_deref(), Some("first"));

        write(&copy.join("scenes/start.scene"), b"mine").unwrap();
        fs::remove_file(copy.join("models/cube.gltf")).unwrap();
        for path in ["project.json", "scenes/start.scene", "models/cube.gltf"] {
            install(path, "second").unwrap();
        }
        install("shaders/new.wgsl", "second").unwrap();
        for _ in 0..2 {
            update(&installed, &copy).unwrap();
            assert_eq!(read("project.json").as_deref(), Some("second"));
            assert_eq!(read("shaders/new.wgsl").as_deref(), Some("second"));
            assert_eq!(read("scenes/start.scene").as_deref(), Some("mine"));
            assert_eq!(read("models/cube.gltf"), None);
        }
    }
}
