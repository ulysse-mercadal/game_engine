//! Lists what breaks the coding style in files or folders.

use coding_style::repository::{self, Checked};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if paths.is_empty() {
        eprintln!("usage: coding_style <file or folder>...");
        return ExitCode::FAILURE;
    }
    let files = match repository::check(&paths) {
        Ok(files) => files,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let problems: usize = files.iter().map(|file| file.problems.len()).sum();
    files.iter().for_each(|file| print!("{file}"));
    println!("{problems} problems in {} files", files.len());
    match files.iter().all(Checked::is_clean) {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
