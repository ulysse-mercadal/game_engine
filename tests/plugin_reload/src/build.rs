use libloading::library_filename;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

/// Builds the plugins, and delivers the libraries that the test chooses.
pub struct Build {
    command: Vec<String>,
    output: PathBuf,
    delivered: TempDir,
}

impl Build {
    /// Reads the arguments of the test: the folder of the libraries, then the command
    /// that builds them.
    pub fn from_arguments() -> Self {
        let mut arguments = std::env::args().skip(1);
        let output = PathBuf::from(arguments.next().expect("missing library directory"));
        Self {
            command: arguments.collect(),
            delivered: tempfile::tempdir_in(&output).expect("the directory is writable"),
            output,
        }
    }

    /// Where the engine finds the libraries.
    pub fn delivered(&self) -> &Path {
        self.delivered.path()
    }

    /// Builds the plugins again.
    ///
    /// # Arguments
    ///
    /// * `second_version` - Which version of them to build.
    pub fn run(&self, second_version: bool) {
        let mut command = Command::new(&self.command[0]);
        command.args(&self.command[1..]);
        if second_version {
            command.env("FIXTURE_SECOND_VERSION", "1");
        } else {
            command.env_remove("FIXTURE_SECOND_VERSION");
        }
        let status = command.status().expect("the build command runs");
        assert!(status.success(), "the build failed");
    }

    /// Gives libraries that were built to the engine.
    ///
    /// # Arguments
    ///
    /// * `crates` - The names of their crates.
    pub fn deliver(&self, crates: &[&str]) {
        for name in crates {
            let file = library_filename(name);
            fs::copy(self.output.join(&file), self.delivered().join(&file))
                .expect("the library was built");
        }
    }

    /// Gives the engine a file that is not a library.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the crate that it is given for.
    pub fn deliver_garbage(&self, name: &str) {
        let path = self.delivered().join(library_filename(name));
        fs::write(path, "not a library").expect("the library can be replaced");
    }
}
