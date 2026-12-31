//! The files of a project, by their path from its folder.

use std::fs::File;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// Every file of a project, sorted, except what is hidden. Folders that are links are
/// not followed, since they can lead back here.
///
/// # Arguments
///
/// * `project` - The folder of the project.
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

/// The path of a file as it is written everywhere. Hidden files are not a part of the
/// project: they belong to other programs.
///
/// On Windows, the end of `a:b` is not another file, so `:` is refused everywhere.
///
/// What does not exist yet will be in the closest folder that does.
///
/// # Arguments
///
/// * `project` - The folder of the project.
/// * `path` - The path, from the folder of the project.
///
/// # Errors
///
/// Fails if the path is empty, has a `:`, a `\` or a null character, leads out of the
/// project, whatever links there are, or has a name that starts with a dot. Fails too if
/// the folder of the project, or what a link leads to, does not exist.
pub fn inside(project: &Path, path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(path);
    let is_valid = !path.is_empty() && !path.contains([':', '\\', '\0']) && is_plain(relative);
    if !is_valid {
        return Err(format!(
            "`{path}` must be the path of a file that is not hidden, from the folder of the \
             project, with `/` between names"
        ));
    }
    let real = |path: &Path| path.canonicalize().map_err(|error| error.to_string());
    let full = project.join(relative);
    let closest = full.ancestors().find(|it| it.symlink_metadata().is_ok());
    if !real(closest.unwrap_or(project))?.starts_with(real(project)?) {
        return Err(format!("`{path}` leads out of the project"));
    }
    Ok(relative.to_owned())
}

/// Whether a path only goes down, through names that are not hidden.
///
/// # Arguments
///
/// * `path` - The path, from the folder of the project.
fn is_plain(path: &Path) -> bool {
    path.components().all(|part| match part {
        Component::Normal(name) => !name.to_string_lossy().starts_with('.'),
        _ => false,
    })
}

/// A path from the folder of the project, written in the same way on every system.
///
/// # Arguments
///
/// * `path` - The file.
pub fn shown(path: &Path) -> String {
    let names = path.iter().map(|name| name.to_string_lossy());
    names.collect::<Vec<_>>().join("/")
}

/// Writes a file of a project, that nobody ever sees written only in part. If it is a link to another file of the
/// project, this one is written and the link stays. Any other link is replaced, so nothing is
/// written elsewhere.
///
/// # Arguments
///
/// * `project` - The folder of the project.
/// * `path` - The file, from this folder.
/// * `content` - What to put in it.
///
/// # Errors
///
/// Fails if the disk refuses it. The old file is still there then.
pub fn write_inside(project: &Path, path: &Path, content: &[u8]) -> std::io::Result<()> {
    let full = project.join(path);
    let target = linked(project, &full);
    write_whole(&target.unwrap_or(full), content)
}

/// The file that a link leads to. `None` if this is not a link, or if it leads to nothing, out of
/// the project or to a hidden file.
///
/// # Arguments
///
/// * `project` - The folder of the project.
/// * `path` - What may be a link.
fn linked(project: &Path, path: &Path) -> Option<PathBuf> {
    if !path.is_symlink() {
        return None;
    }
    let target = path.canonicalize().ok()?;
    let project = project.canonicalize().ok()?;
    let is_inside = target.strip_prefix(project).is_ok_and(is_plain);
    is_inside.then_some(target)
}

/// Writes a file, that nobody ever sees written only in part.
///
/// A draft that was left there is removed first, since it can be a link to somewhere
/// else.
///
/// The content is on the disk before the name, or a power cut could leave an empty
/// file.
///
/// # Arguments
///
/// * `path` - The file, which is replaced if there is one.
/// * `content` - What to put in it.
///
/// # Errors
///
/// Fails if the disk refuses it. The old file is still there then.
fn write_whole(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let draft = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    _ = std::fs::remove_file(&draft);
    let write = || {
        let mut file = File::create_new(&draft)?;
        file.write_all(content)?;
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
