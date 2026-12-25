//! The files of a project, by their path from its folder.

use std::fs::File;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// Every file, sorted, except what is hidden.
pub fn all(project: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(project.join(&folder));
        for entry in entries.into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = folder.join(entry.file_name());
            // Folders that are links are not followed, since they can lead back here.
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(path),
                Ok(_) => found.push(path),
                Err(_) => {}
            }
        }
    }
    found.sort();
    found
}

/// The path as it is written everywhere, if it is in the project whatever links there are.
/// Hidden files are not a part of it: they belong to other programs.
pub fn inside(project: &Path, path: &str) -> Result<PathBuf, String> {
    let is_plain = |part: Component| match part {
        Component::Normal(name) => !name.to_string_lossy().starts_with('.'),
        _ => false,
    };
    // On Windows, the end of `a:b` is not another file.
    let relative = Path::new(path);
    let is_valid = !path.is_empty()
        && !path.contains([':', '\\', '\0'])
        && relative.components().all(is_plain);
    if !is_valid {
        return Err(format!(
            "`{path}` must be the path of a file that is not hidden, from the folder of the \
             project, with `/` between names"
        ));
    }
    let real = |path: &Path| path.canonicalize().map_err(|error| error.to_string());
    let full = project.join(relative);
    // What does not exist yet will be in the closest folder that does.
    let closest = full.ancestors().find(|it| it.symlink_metadata().is_ok());
    if !real(closest.unwrap_or(project))?.starts_with(real(project)?) {
        return Err(format!("`{path}` leads out of the project"));
    }
    Ok(relative.to_owned())
}

/// A path from the folder of the project, written in the same way on every system.
pub fn shown(path: &Path) -> String {
    let names = path.iter().map(|name| name.to_string_lossy());
    names.collect::<Vec<_>>().join("/")
}

/// Nobody ever sees a file that is only written in part.
pub fn write_whole(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let draft = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    // One that was left there, or a link to somewhere else.
    _ = std::fs::remove_file(&draft);
    let write = || {
        let mut file = File::create_new(&draft)?;
        file.write_all(content)?;
        // On the disk before the name, or a power cut could leave an empty file.
        file.sync_all()?;
        std::fs::rename(&draft, path)
    };
    write().inspect_err(|_| _ = std::fs::remove_file(&draft))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_stays_in_the_project() {
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().join("project");
        std::fs::create_dir_all(project.join("scenes")).unwrap();
        for path in ["scenes/new/a.scene", "b.wgsl"] {
            assert_eq!(inside(&project, path), Ok(path.into()));
        }
        for path in [
            "",
            "..",
            "../a",
            "scenes/../../a",
            "/etc/passwd",
            ".git/config",
            "scenes/.a",
            "C:\\a",
            "a:b",
        ] {
            assert!(inside(&project, path).is_err(), "{path}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_does_not_lead_out_of_the_project() {
        use std::os::unix::fs::symlink;
        let folder = tempfile::tempdir().unwrap();
        let project = folder.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        symlink(folder.path(), project.join("out")).unwrap();
        symlink(folder.path().join("missing"), project.join("broken")).unwrap();
        for path in ["out", "out/a", "broken"] {
            assert!(inside(&project, path).is_err(), "{path}");
        }
    }
}
