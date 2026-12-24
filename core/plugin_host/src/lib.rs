//! Loads plugins from shared libraries, and reloads them when they are rebuilt.

mod copies;
mod library;
mod stamp;
mod target;

use copies::Copies;
use engine::PluginError;
use library::PluginLibrary;
use stamp::Stamp;
use std::io;
use std::marker::PhantomData;
use std::path::PathBuf;
pub use target::Target;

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
    #[error("{} is still being written", .0.display())]
    BeingWritten(PathBuf),
    #[error("the plugin of {} cannot be created: {message}", path.display())]
    Create { path: PathBuf, message: String },
    #[error(transparent)]
    Plugin(#[from] PluginError),
}

impl HostError {
    /// Whether the same file could work a moment later.
    fn may_go_away(&self) -> bool {
        matches!(self, Self::Io { .. } | Self::BeingWritten(_))
    }
}

/// Links the plugins of an [`Engine`](engine::Engine), or of another [`Target`], to
/// the library files they come from.
///
/// The contracts are libraries too, and the program must be linked to all those that its
/// plugins use. They are not looked for anywhere else.
///
/// Libraries are never unloaded, since the target may keep pointers to their code
/// and constants.
pub struct PluginHost<T> {
    directory: PathBuf,
    copies: Copies,
    watched: Vec<Watched>,
    target: PhantomData<fn(T)>,
}

struct Watched {
    /// Name of the plugin's crate.
    name: String,
    /// Version of the file at the last look, if it was there.
    seen: Option<Stamp>,
    /// What the target runs. `None` if nothing could be installed so far.
    installed: Option<Installed>,
}

struct Installed {
    stamp: Stamp,
    plugin: &'static str,
}

/// Plugin ready to be installed.
struct Candidate<P: ?Sized> {
    name: String,
    installed: Installed,
    code: Box<P>,
}

/// Outcome of [`PluginHost::reload_changed`].
#[derive(Debug, Default)]
pub struct Reload {
    /// Names of the libraries whose new version was installed.
    pub reloaded: Vec<String>,
    pub errors: Vec<HostError>,
}

impl<T: Target> PluginHost<T> {
    /// `directory` is where the build puts the libraries.
    pub fn new(directory: impl Into<PathBuf>) -> io::Result<Self> {
        let directory = directory.into();
        Ok(Self {
            copies: Copies::new(&directory)?,
            directory,
            watched: Vec::new(),
            target: PhantomData,
        })
    }

    /// Loads the plugin built from the crate `name` and installs it.
    ///
    /// The file is watched even if this fails, so that a fixed build is picked
    /// up by [`PluginHost::reload_changed`].
    pub fn load(&mut self, target: &mut T, name: &str) -> Result<(), HostError> {
        let seen = Stamp::of(&self.library_path(name)).ok();
        match self.watched.iter_mut().find(|known| known.name == name) {
            Some(known) => known.seen = seen,
            None => self.watched.push(Watched {
                name: name.to_owned(),
                seen,
                installed: None,
            }),
        }
        self.install(target, &[name.to_owned()])
    }

    /// Uninstalls the plugin built from the crate `name` and stops watching it.
    pub fn unload(&mut self, target: &mut T, name: &str) -> bool {
        let Some(index) = self.watched.iter().position(|known| known.name == name) else {
            return false;
        };
        let installed = self.watched.remove(index).installed;
        installed.is_some_and(|installed| target.uninstall(installed.plugin))
    }

    /// Installs the libraries that were rebuilt. Call it between two frames, once
    /// the build is over: a library that is only half written can crash the
    /// process.
    ///
    /// Running plugins are swapped together, because a change in a `_types` crate
    /// rebuilds several of them. If one is refused, the previous versions all
    /// keep running, and all of them are tried again after the next change.
    /// Plugins that never worked are tried one by one, and do not hold back the
    /// others.
    pub fn reload_changed(&mut self, target: &mut T) -> Reload {
        self.forget_uninstalled(target);
        let mut reload = Reload::default();
        if !self.look_for_changes(&mut reload.errors) {
            return reload;
        }
        let outdated = self.watched.iter().filter(|known| known.is_outdated());
        let (running, others): (Vec<_>, Vec<_>) =
            outdated.partition(|known| known.installed.is_some());
        let names = |batch: &[&Watched]| batch.iter().map(|known| known.name.clone()).collect();
        let mut batches: Vec<Vec<String>> = vec![names(&running)];
        batches.extend(others.chunks(1).map(names));

        for batch in batches {
            match self.install(target, &batch) {
                Ok(()) => reload.reloaded.extend(batch),
                Err(error) => {
                    if error.may_go_away() {
                        self.look_again(&batch);
                    }
                    reload.errors.push(error);
                }
            }
        }
        reload
    }

    /// Makes these files count as changed next time.
    fn look_again(&mut self, names: &[String]) {
        for known in &mut self.watched {
            if names.contains(&known.name) {
                known.seen = None;
            }
        }
    }

    /// Plugins may also be uninstalled directly through the engine.
    fn forget_uninstalled(&mut self, target: &T) {
        self.watched.retain(|known| match &known.installed {
            Some(installed) => target.is_installed(installed.plugin),
            None => true,
        });
    }

    /// Returns whether a file changed since the last look.
    fn look_for_changes(&mut self, errors: &mut Vec<HostError>) -> bool {
        let mut changed = false;
        for index in 0..self.watched.len() {
            let path = self.library_path(&self.watched[index].name);
            let seen = match Stamp::of(&path) {
                Ok(stamp) => Some(stamp),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(source) => {
                    errors.push(HostError::Io { path, source });
                    continue;
                }
            };
            let known = &mut self.watched[index];
            changed |= known.seen != seen;
            known.seen = seen;
        }
        changed
    }

    /// Installs all of these plugins, or none.
    fn install(&mut self, target: &mut T, names: &[String]) -> Result<(), HostError> {
        if names.is_empty() {
            return Ok(());
        }
        let candidates = names.iter().map(|name| self.open(name));
        let candidates: Vec<_> = candidates.collect::<Result<_, _>>()?;
        self.check_ids(&candidates, names)?;
        let replaced: Vec<_> = (self.watched.iter())
            .filter(|known| names.contains(&known.name))
            .filter_map(|known| Some(known.installed.as_ref()?.plugin))
            .collect();

        let mut plugins = Vec::new();
        let mut installed = Vec::new();
        for candidate in candidates {
            plugins.push(candidate.code);
            installed.push((candidate.name, candidate.installed));
        }
        target.replace(&replaced, plugins)?;
        for (name, installed) in installed {
            if let Some(known) = self.watched.iter_mut().find(|known| known.name == name) {
                known.installed = Some(installed);
            }
        }
        Ok(())
    }

    /// The engine takes a plugin with a known id for a new version of it, but it
    /// could also come from another library, copied without changing the id.
    fn check_ids(
        &self,
        candidates: &[Candidate<T::Plugin>],
        names: &[String],
    ) -> Result<(), PluginError> {
        let others = self.watched.iter();
        let others = others.filter(|known| !names.contains(&known.name));
        for installed in others.filter_map(|known| known.installed.as_ref()) {
            let id = installed.plugin;
            if candidates.iter().any(|new| new.installed.plugin == id) {
                return Err(PluginError::DuplicateId(id));
            }
        }
        Ok(())
    }

    fn open(&mut self, name: &str) -> Result<Candidate<T::Plugin>, HostError> {
        let path = self.library_path(name);
        let (copy, stamp) = self.copies.copy(&path)?;
        let library = PluginLibrary::<T>::open(&path, &copy, name)?;
        let (plugin, code) = library
            .create_plugin()
            .map_err(|message| HostError::Create { path, message })?;
        Ok(Candidate {
            name: name.to_owned(),
            installed: Installed { stamp, plugin },
            code,
        })
    }

    fn library_path(&self, name: &str) -> PathBuf {
        self.directory.join(libloading::library_filename(name))
    }
}

impl Watched {
    fn is_outdated(&self) -> bool {
        let running = self.installed.as_ref().map(|installed| installed.stamp);
        self.seen.is_some() && self.seen != running
    }
}
