//! Which files to copy to bring some in the project.

use editor_api::ui_kit::tr_with;
use std::collections::HashMap;
use std::fmt::Display;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};

const BLOCK: usize = 64 * 1024;

/// A file to copy in the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileCopy {
    pub from: PathBuf,
    /// From the folder of the assets.
    pub to: PathBuf,
}

/// Every file to copy to have some in the project.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub copies: Vec<FileCopy>,
    /// What the user has to know about files that will be missing.
    pub problems: Vec<String>,
}

impl Plan {
    /// Prepares the import of files.
    ///
    /// # Arguments
    ///
    /// * `files` - The files that the user chose.
    /// * `assets` - The folder of the assets, on the disk.
    /// * `folder` - Where to put the files, from the folder of the assets.
    /// * `related` - Tells which files each one needs, from its own folder.
    pub fn new(
        files: &[PathBuf],
        assets: &Path,
        folder: &str,
        related: impl Fn(&Path) -> Result<Vec<String>, String>,
    ) -> Self {
        let mut plan = Self::default();
        for file in files {
            let copies = copies(file, Path::new(folder), &related, &mut plan.problems);
            match copies {
                Ok(copies) => plan.add(copies, assets),
                Err(error) => plan.problems.push(error),
            }
        }
        plan
    }

    /// Adds files to copy, except those that are there already.
    ///
    /// # Arguments
    ///
    /// * `copies` - The files to copy.
    /// * `assets` - The folder of the assets, on the disk.
    fn add(&mut self, copies: Vec<FileCopy>, assets: &Path) {
        for copy in copies {
            let places = (
                copy.from.canonicalize(),
                assets.join(&copy.to).canonicalize(),
            );
            let is_there = matches!(places, (Ok(from), Ok(to)) if from == to);
            if !is_there && !self.copies.contains(&copy) {
                self.copies.push(copy);
            }
        }
    }
}

/// A file with those it needs, which come first: nobody sees it without them.
///
/// # Arguments
///
/// * `file` - The file.
/// * `folder` - Where to put the files, from the folder of the assets.
/// * `related` - Tells which files it needs, from its own folder.
/// * `problems` - Gets what is wrong with the files that it needs.
fn copies(
    file: &Path,
    folder: &Path,
    related: impl Fn(&Path) -> Result<Vec<String>, String>,
    problems: &mut Vec<String>,
) -> Result<Vec<FileCopy>, String> {
    let name = file.file_name().filter(|_| file.is_file());
    let name =
        name.ok_or_else(|| tr_with("{file} is not a file.", &[("file", &file.display())]))?;
    let mut copies = Vec::new();
    let shown = file.display();
    let related = related(file).map_err(|error| {
        let values: [(&str, &dyn Display); 2] = [("file", &shown), ("error", &error)];
        tr_with("{file} cannot be read: {error}", &values)
    })?;
    for path in related {
        let values: [(&str, &dyn Display); 2] = [("file", &shown), ("path", &path)];
        let to = simplify(&folder.join(&path)).ok_or_else(|| {
            let text = "{file} needs {path}, which would be out of the folder of the assets.";
            tr_with(text, &values)
        })?;
        if is_hidden(Path::new(&path)) {
            let text = "{file} needs {path}, which is hidden and is not copied.";
            problems.push(tr_with(text, &values));
            continue;
        }
        let from = file.with_file_name(&path);
        match from.is_file() {
            true => copies.push(FileCopy { from, to }),
            false => {
                let text = "{file} needs {path}, which does not exist.";
                problems.push(tr_with(text, &values));
            }
        }
    }
    copies.push(FileCopy {
        from: file.to_owned(),
        to: folder.join(name),
    });
    Ok(copies)
}

/// Whether a path goes through a hidden file or folder. A model has no reason to need one, which
/// could be a secret of the user, and nobody would see its copy among the assets.
///
/// # Arguments
///
/// * `path` - The path.
fn is_hidden(path: &Path) -> bool {
    path.components().any(|part| match part {
        Component::Normal(name) => name.as_encoded_bytes().starts_with(b"."),
        _ => false,
    })
}

/// Resolves the `..` of a path. `None` if it leads out of its folder.
///
/// # Arguments
///
/// * `path` - The path.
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

/// Files of the project that would be lost, since they are replaced by others. Upper
/// and lower case are the same here, because some systems do not see the case.
///
/// # Arguments
///
/// * `copies` - The files to copy.
/// * `assets` - The folder of the assets, on the disk.
///
/// # Errors
///
/// Fails if two different files go to the same place.
pub fn replaced(copies: &[FileCopy], assets: &Path) -> Result<Vec<String>, String> {
    let mut sources: HashMap<String, &Path> = HashMap::new();
    let mut replaced = Vec::new();
    for FileCopy { from, to } in copies {
        let place = to.to_string_lossy().to_lowercase();
        let other = sources.insert(place, from);
        if let Some(other) = other.filter(|other| !has_same_content(other, from)) {
            let text = "{first} and {second} would go to the same place. Import them in \
                        different folders.";
            let values: [(&str, &dyn Display); 2] =
                [("first", &other.display()), ("second", &from.display())];
            return Err(tr_with(text, &values));
        }
        let old = assets.join(to);
        if old.exists() && !has_same_content(from, &old) {
            replaced.push(shown(to));
        }
    }
    Ok(replaced)
}

/// Whether two files have the same content. Those that cannot be read do not.
///
/// # Arguments
///
/// * `a` - A file.
/// * `b` - The other one.
fn has_same_content(a: &Path, b: &Path) -> bool {
    let compare = || -> io::Result<bool> {
        let (a, b) = (File::open(a)?, File::open(b)?);
        if a.metadata()?.len() != b.metadata()?.len() {
            return Ok(false);
        }
        let mut readers = [a, b].map(|file| BufReader::with_capacity(BLOCK, file).bytes());
        let [a, b] = &mut readers;
        for (a, b) in a.zip(b) {
            if a? != b? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    compare().unwrap_or(false)
}

/// A path as it is written in scenes.
///
/// # Arguments
///
/// * `path` - The path.
pub fn shown(path: &Path) -> String {
    let names = path.iter().map(|name| name.to_string_lossy());
    names.collect::<Vec<_>>().join("/")
}

/// An error about a file, for the user.
///
/// # Arguments
///
/// * `path` - The file.
/// * `error` - The error.
fn about(path: &Path, error: &dyn Display) -> String {
    let values: [(&str, &dyn Display); 2] = [("path", &path.display()), ("error", error)];
    tr_with("{path}: {error}", &values)
}

/// Copies every file. The project only changes once all of them are on its disk, so that
/// nobody sees a file in part.
///
/// # Arguments
///
/// * `copies` - The files to copy.
/// * `assets` - The folder of the assets, on the disk.
///
/// # Errors
///
/// Fails if a file cannot be copied.
pub fn copy_all(copies: &[FileCopy], assets: &Path) -> Result<(), String> {
    let mut drafts = Vec::new();
    let result = copies.iter().try_for_each(|copy| {
        let to = assets.join(&copy.to);
        let draft = draft_of(&to, drafts.len());
        drafts.push((draft.clone(), to.clone()));
        write_draft(&copy.from, &draft).map_err(|error| about(&to, &error))
    });
    let result = result.and_then(|()| {
        drafts.iter().try_for_each(|(draft, to)| {
            let moved = std::fs::rename(draft, to);
            moved.map_err(|error| about(to, &error))
        })
    });
    if result.is_err() {
        for (draft, _) in &drafts {
            _ = std::fs::remove_file(draft);
        }
    }
    result
}

/// Where to write a file before it replaces the real one. It is hidden, so that it is
/// not shown with the others.
///
/// # Arguments
///
/// * `path` - The real one.
/// * `number` - A number that no other draft of the same import has.
fn draft_of(path: &Path, number: usize) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{name}.{number}.tmp"))
}

/// Copies a file, and creates the folder that it goes to.
///
/// # Arguments
///
/// * `from` - The file.
/// * `draft` - Where to copy it.
fn write_draft(from: &Path, draft: &Path) -> io::Result<()> {
    if let Some(folder) = draft.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::copy(from, draft).map(drop)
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

    /// Every file needs this one.
    ///
    /// # Arguments
    ///
    /// * `path` - The file that is needed.
    fn needs(path: &'static str) -> impl Fn(&Path) -> Result<Vec<String>, String> {
        move |_| Ok(vec![path.to_owned()])
    }

    fn nothing(_: &Path) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }

    #[test]
    fn a_file_comes_after_those_it_needs() {
        let (_root, assets, from) = folders();
        let files = [from.join("tree.gltf")];
        let plan = Plan::new(&files, &assets, "models", needs("images/bark.png"));
        assert!(plan.problems.is_empty());
        let places: Vec<_> = plan.copies.iter().map(|copy| shown(&copy.to)).collect();
        assert_eq!(places, ["models/images/bark.png", "models/tree.gltf"]);
        assert_eq!(replaced(&plan.copies, &assets), Ok(Vec::new()));
        copy_all(&plan.copies, &assets).unwrap();
        let read = |path: &str| std::fs::read_to_string(assets.join(path)).unwrap();
        assert_eq!(read("models/tree.gltf"), "tree");
        assert_eq!(read("models/images/bark.png"), "bark");
        assert_eq!(replaced(&plan.copies, &assets), Ok(Vec::new()));

        std::fs::write(assets.join("models/tree.gltf"), "mine").unwrap();
        let replaced = replaced(&plan.copies, &assets);
        assert_eq!(replaced, Ok(vec!["models/tree.gltf".to_owned()]));
    }

    #[test]
    fn a_file_that_is_already_there_is_not_copied() {
        let (_root, assets, _) = folders();
        let file = assets.join("models/tree.gltf");
        std::fs::write(&file, "tree").unwrap();
        let plan = Plan::new(&[file], &assets, "models", nothing);
        assert_eq!(plan, Plan::default());
    }

    #[test]
    fn a_file_comes_even_if_another_cannot() {
        let (_root, assets, from) = folders();
        let files = [from.clone(), from.join("tree.gltf")];
        let plan = Plan::new(&files, &assets, "", needs("missing.png"));
        assert_eq!(plan.copies.len(), 1);
        assert_eq!(plan.problems.len(), 2, "{:?}", plan.problems);
    }

    #[test]
    fn nothing_is_copied_out_of_the_project() {
        let (_root, assets, from) = folders();
        std::fs::write(from.with_file_name("secret"), "").unwrap();
        let files = [from.join("tree.gltf")];
        let plan = Plan::new(&files, &assets, "", needs("../secret"));
        assert!(plan.copies.is_empty());
        assert_eq!(plan.problems.len(), 1);
    }

    /// The panel does not show them, so nobody would know that they were copied.
    #[test]
    fn a_hidden_file_is_not_copied() {
        let (_root, assets, from) = folders();
        for path in ["../.ssh/id_rsa", ".ssh/id_rsa", "images/.key"] {
            let file = from.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "secret").unwrap();
            let files = [from.join("tree.gltf")];
            let plan = Plan::new(&files, &assets, "models", needs(path));
            assert_eq!(plan.copies.len(), 1, "{path}: {:?}", plan.copies);
            assert_eq!(plan.copies[0].from, files[0]);
            assert_eq!(plan.problems.len(), 1, "{path}");
        }
        std::fs::write(from.with_file_name("bark.png"), "bark").unwrap();
        let files = [from.join("tree.gltf")];
        let plan = Plan::new(&files, &assets, "models", needs("../bark.png"));
        assert!(plan.problems.is_empty(), "{:?}", plan.problems);
        assert_eq!(plan.copies.len(), 2);
    }

    #[test]
    fn a_file_does_not_take_the_place_of_another_that_comes_with_it() {
        let (_root, assets, from) = folders();
        std::fs::write(from.join("images/Tree.gltf"), "other").unwrap();
        let files = [from.join("tree.gltf"), from.join("images/Tree.gltf")];
        let plan = Plan::new(&files, &assets, "", nothing);
        assert!(replaced(&plan.copies, &assets).is_err());
        std::fs::write(from.join("images/Tree.gltf"), "tree").unwrap();
        assert!(replaced(&plan.copies, &assets).is_ok());
    }

    #[test]
    fn the_project_stays_as_it_was_when_a_copy_fails() {
        let (_root, assets, from) = folders();
        std::fs::write(assets.join("tree.gltf"), "mine").unwrap();
        let copy = |from: PathBuf, to: &str| FileCopy {
            from,
            to: to.into(),
        };
        let copies = [
            copy(from.join("tree.gltf"), "tree.gltf"),
            copy(from.join("missing"), "missing"),
        ];
        assert!(copy_all(&copies, &assets).is_err());
        let left: Vec<_> = std::fs::read_dir(&assets).unwrap().flatten().collect();
        assert_eq!(left.len(), 2, "{left:?}");
        let kept = std::fs::read_to_string(assets.join("tree.gltf")).unwrap();
        assert_eq!(kept, "mine");
    }
}
