//! Loads plugins from shared libraries, and reloads them when they are rebuilt.

mod library;
mod stamp;

use engine::{Engine, PluginError};
use library::PluginLibrary;
use stamp::Stamp;
use std::io;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("cannot read plugin library {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("cannot load {}: {source}", path.display())]
    Load {
        path: PathBuf,
        source: libloading::Error,
    },
    #[error("{} was built against another version of the engine, rebuild the whole project", .0.display())]
    IncompatibleBuild(PathBuf),
    #[error(transparent)]
    Plugin(#[from] PluginError),
}

/// Links the plugins of an [`Engine`] to the library files they come from.
///
/// Libraries are copied before they are loaded, so that the build can replace
/// the original. They are never unloaded, since the engine may keep pointers to
/// their code and constants.
pub struct PluginHost {
    directory: PathBuf,
    copies: TempDir,
    copy_count: u32,
    watched: Vec<Watched>,
}

struct Watched {
    /// Name of the plugin's crate.
    name: String,
    stamp: Stamp,
    /// Whether a version of it was installed.
    installed: bool,
}

/// Outcome of [`PluginHost::reload_changed`].
#[derive(Debug, Default)]
pub struct Reload {
    /// Names of the plugins that now run their new version.
    pub reloaded: Vec<String>,
    pub errors: Vec<HostError>,
}

impl PluginHost {
    /// `directory` is where the build puts the libraries.
    pub fn new(directory: impl Into<PathBuf>) -> io::Result<Self> {
        Ok(Self {
            directory: directory.into(),
            copies: tempfile::Builder::new()
                .prefix("engine-plugins-")
                .tempdir()?,
            copy_count: 0,
            watched: Vec::new(),
        })
    }

    /// Loads the plugin built from the crate `name` and installs it.
    ///
    /// The file is watched even if this fails, so that a fixed build is picked
    /// up by [`PluginHost::reload_changed`].
    pub fn load(&mut self, engine: &mut Engine, name: &str) -> Result<(), HostError> {
        let stamp = self.stamp(name)?;
        self.watched.retain(|watched| watched.name != name);
        self.watched.push(Watched {
            name: name.to_owned(),
            stamp,
            installed: false,
        });
        self.install(engine, &[name.to_owned()])
    }

    /// Reloads the libraries that were rebuilt. Call it between two frames, once
    /// the build is over.
    ///
    /// Running plugins are swapped together, because a change in a `_types` crate
    /// rebuilds several of them. If one is refused, the previous versions all
    /// keep running. Plugins that could not be loaded before are tried one by
    /// one, and do not hold back the others.
    pub fn reload_changed(&mut self, engine: &mut Engine) -> Reload {
        let mut reload = Reload::default();
        let changed = self.take_changed(&mut reload.errors);
        let (running, others): (Vec<_>, Vec<_>) = changed
            .into_iter()
            .partition(|name| self.is_installed(name));
        let batches = others.into_iter().map(|name| vec![name]);
        for batch in std::iter::once(running).chain(batches) {
            match self.install(engine, &batch) {
                Ok(()) => reload.reloaded.extend(batch),
                Err(error) => reload.errors.push(error),
            }
        }
        reload
    }

    fn install(&mut self, engine: &mut Engine, names: &[String]) -> Result<(), HostError> {
        if names.is_empty() {
            return Ok(());
        }
        let libraries = names.iter().map(|name| self.open(name));
        let libraries: Vec<_> = libraries.collect::<Result<_, _>>()?;
        engine.install(libraries.iter().map(PluginLibrary::create_plugin).collect())?;
        for watched in &mut self.watched {
            watched.installed |= names.contains(&watched.name);
        }
        Ok(())
    }

    fn is_installed(&self, name: &str) -> bool {
        self.watched
            .iter()
            .any(|watched| watched.name == name && watched.installed)
    }

    /// Lists the files written since the last call. They count as seen even if
    /// they turn out to be broken, so that an error is only reported once.
    fn take_changed(&mut self, errors: &mut Vec<HostError>) -> Vec<String> {
        let mut changed = Vec::new();
        for index in 0..self.watched.len() {
            match self.stamp(&self.watched[index].name) {
                Ok(stamp) if stamp != self.watched[index].stamp => {
                    let watched = &mut self.watched[index];
                    watched.stamp = stamp;
                    changed.push(watched.name.clone());
                }
                Ok(_) => {}
                Err(error) => errors.push(error),
            }
        }
        changed
    }

    fn stamp(&self, name: &str) -> Result<Stamp, HostError> {
        let path = self.library_path(name);
        Stamp::of(&path).map_err(|source| HostError::Io { path, source })
    }

    fn open(&mut self, name: &str) -> Result<PluginLibrary, HostError> {
        let path = self.library_path(name);
        let copy = self.copy(&path)?;
        PluginLibrary::open(&path, &copy, name)
    }

    /// Each copy has its own name, or the system would hand back the library
    /// that is already loaded.
    fn copy(&mut self, path: &Path) -> Result<PathBuf, HostError> {
        let file_name = path.file_name().unwrap_or_default().to_string_lossy();
        let copy = self.copies.path();
        let copy = copy.join(format!("{}-{file_name}", self.copy_count));
        self.copy_count += 1;
        match std::fs::copy(path, &copy) {
            Ok(_) => Ok(copy),
            Err(source) => Err(HostError::Io {
                path: path.to_owned(),
                source,
            }),
        }
    }

    fn library_path(&self, name: &str) -> PathBuf {
        self.directory.join(libloading::library_filename(name))
    }
}
