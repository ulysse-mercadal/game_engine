//! Which files to copy to bring some in the project.

use std::path::{Component, Path, PathBuf};

/// A file to copy in the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileCopy {
    pub from: PathBuf,
    pub to: PathBuf,
}

/// Every file to copy to have `files` in a folder of the project, with those they need.
/// `related` tells which ones, from the folder of the file.
pub fn plan(
    files: &[PathBuf],
    assets: &Path,
    folder: &str,
    related: impl Fn(&Path) -> Result<Vec<String>, String>,
) -> Result<Vec<FileCopy>, String> {
    let mut copies = Vec::new();
    for file in files {
        let shown = file.display();
        let name = file.file_name().filter(|_| file.is_file());
        let name = name.ok_or_else(|| format!("{shown} n'est pas un fichier."))?;
        let target = Path::new(folder);
        add(&mut copies, file.clone(), assets.join(target).join(name));
        let related = related(file).map_err(|error| format!("{shown} : {error}"))?;
        for path in related {
            let from = file.with_file_name(&path);
            if !from.is_file() {
                return Err(format!("{shown} a besoin de {path}, qui est introuvable."));
            }
            let inside = simplify(&target.join(&path)).ok_or_else(|| {
                format!("{shown} a besoin de {path}, qui irait hors du dossier des assets.")
            })?;
            add(&mut copies, from, assets.join(inside));
        }
    }
    Ok(copies)
}

/// Leaves out what is there already.
fn add(copies: &mut Vec<FileCopy>, from: PathBuf, to: PathBuf) {
    let is_same_place = match (from.canonicalize(), to.canonicalize()) {
        (Ok(from), Ok(to)) => from == to,
        _ => false,
    };
    let copy = FileCopy { from, to };
    if !is_same_place && !copies.contains(&copy) {
        copies.push(copy);
    }
}

/// Copies whose target is another file, that would be lost.
pub fn replaced(copies: &[FileCopy]) -> Vec<&FileCopy> {
    let is_other = |copy: &&FileCopy| copy.to.exists() && !has_same_content(copy);
    copies.iter().filter(is_other).collect()
}

fn has_same_content(copy: &FileCopy) -> bool {
    let size = |path: &Path| std::fs::metadata(path).map(|it| it.len()).ok();
    let is_same_size = size(&copy.from) == size(&copy.to);
    let read = |path: &Path| std::fs::read(path).ok();
    is_same_size && read(&copy.from) == read(&copy.to)
}

/// Resolves the `..` of a path. `None` if it leads out of its folder.
fn simplify(path: &Path) -> Option<PathBuf> {
    let mut simple = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => simple.push(name),
            Component::CurDir => {}
            Component::ParentDir if simple.pop() => {}
            _ => return None,
        }
    }
    Some(simple)
}

/// Copies every file. Stops at the first that fails.
pub fn copy_all(copies: &[FileCopy]) -> Result<(), String> {
    for copy in copies {
        let result = copy_whole(copy);
        result.map_err(|error| format!("{} : {error}", copy.to.display()))?;
    }
    Ok(())
}

/// Nobody ever sees a file that is only copied in part.
fn copy_whole(FileCopy { from, to }: &FileCopy) -> std::io::Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    // Hidden, so that it is not shown with the others.
    let draft = to.with_file_name(format!(".{name}.tmp"));
    let result = std::fs::copy(from, &draft).and_then(|_| std::fs::rename(&draft, to));
    result.inspect_err(|_| _ = std::fs::remove_file(&draft))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project, and a file from elsewhere that needs others.
    fn folders() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let assets = root.path().join("assets");
        let from = root.path().join("downloads");
        std::fs::create_dir_all(assets.join("models")).unwrap();
        std::fs::create_dir_all(from.join("images")).unwrap();
        std::fs::write(from.join("tree.gltf"), "tree").unwrap();
        std::fs::write(from.join("images/bark.png"), "bark").unwrap();
        (root, assets, from)
    }

    fn needs(path: &'static str) -> impl Fn(&Path) -> Result<Vec<String>, String> {
        move |_| Ok(vec![path.to_owned()])
    }

    #[test]
    fn a_file_comes_with_those_it_needs() {
        let (_root, assets, from) = folders();
        let files = [from.join("tree.gltf")];
        let copies = plan(&files, &assets, "models", needs("images/bark.png")).unwrap();
        assert_eq!(copies.len(), 2);
        assert!(replaced(&copies).is_empty());
        copy_all(&copies).unwrap();
        let read = |path: &str| std::fs::read_to_string(assets.join(path)).unwrap();
        assert_eq!(read("models/tree.gltf"), "tree");
        assert_eq!(read("models/images/bark.png"), "bark");
        assert!(replaced(&copies).is_empty());

        std::fs::write(assets.join("models/tree.gltf"), "mine").unwrap();
        assert_eq!(replaced(&copies), [&copies[0]]);
    }

    #[test]
    fn a_file_that_is_already_there_is_not_copied() {
        let (_root, assets, _) = folders();
        let file = assets.join("models/tree.gltf");
        std::fs::write(&file, "tree").unwrap();
        let none = |_: &Path| Ok(Vec::new());
        assert_eq!(plan(&[file], &assets, "models", none), Ok(Vec::new()));
    }

    #[test]
    fn nothing_is_copied_out_of_the_project_or_without_what_it_needs() {
        let (_root, assets, from) = folders();
        let files = [from.join("tree.gltf")];
        std::fs::write(from.with_file_name("secret"), "").unwrap();
        for path in ["../secret", "missing.png"] {
            assert!(plan(&files, &assets, "", needs(path)).is_err(), "{path}");
        }
        assert!(plan(&[from], &assets, "", |_| Ok(Vec::new())).is_err());
    }
}
