//! Checks files on the disk.

use crate::Problem;
use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

/// Cargo and CMake leave these files in the folders they build in.
const BUILD_MARKS: [&str; 2] = ["CACHEDIR.TAG", "CMakeCache.txt"];

/// A file, and what breaks the rules in it.
#[derive(Clone, Debug)]
pub struct Checked {
    pub path: PathBuf,
    pub problems: Vec<Problem>,
}

impl Checked {
    /// Whether the file follows the rules.
    pub fn is_clean(&self) -> bool {
        self.problems.is_empty()
    }
}

impl fmt::Display for Checked {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.display();
        let mut problems = self.problems.iter();
        problems.try_for_each(|problem| writeln!(formatter, "{path}:{problem}"))
    }
}

/// Checks files, and every Rust file and shader of the folders.
///
/// # Arguments
///
/// * `paths` - The files and folders.
///
/// # Errors
///
/// Fails if a path cannot be read, or if a file is not valid Rust.
pub fn check(paths: &[PathBuf]) -> io::Result<Vec<Checked>> {
    let mut files = Vec::new();
    for path in paths {
        collect(path, &mut files)?;
    }
    files.sort();
    files.dedup();
    files.into_iter().map(check_file).collect()
}

/// Lists the Rust files and the shaders at a path, without what builds leave and without following links.
///
/// # Arguments
///
/// * `path` - A file or a folder.
/// * `files` - Receives the files.
fn collect(path: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    if fs::metadata(path)?.is_file() {
        files.push(path.to_path_buf());
        return Ok(());
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        let is_code = is_shader(&path) || path.extension().is_some_and(|it| it == "rs");
        let is_built = BUILD_MARKS.iter().any(|mark| path.join(mark).exists());
        if (kind.is_file() && is_code) || (kind.is_dir() && !is_built) {
            collect(&path, files)?;
        }
    }
    Ok(())
}

/// Whether a file is a shader.
///
/// # Arguments
///
/// * `path` - Where the file is.
fn is_shader(path: &Path) -> bool {
    path.extension().is_some_and(|it| it == "wgsl")
}

/// Checks one file.
///
/// # Arguments
///
/// * `path` - Where the file is.
fn check_file(path: PathBuf) -> io::Result<Checked> {
    let source = fs::read_to_string(&path)?;
    if is_shader(&path) {
        let problems = crate::check_shader(&source);
        return Ok(Checked { path, problems });
    }
    match crate::check(&source) {
        Ok(problems) => Ok(Checked { path, problems }),
        Err(error) => Err(io::Error::other(format!("{}: {error}", path.display()))),
    }
}
