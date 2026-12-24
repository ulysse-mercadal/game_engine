use crate::{HostError, Target};
use engine_api::PluginEntry;
use engine_api::ecs::catch_panic;
use libloading::Library;
use std::path::Path;

/// A loaded library that is known to match this build of the engine.
pub struct PluginLibrary<T: Target> {
    entry: &'static PluginEntry<T::Plugin>,
}

impl<T: Target> PluginLibrary<T> {
    /// Loads `copy`, a copy of `original` built from `crate_name`.
    pub fn open(original: &Path, copy: &Path, crate_name: &str) -> Result<Self, HostError> {
        let load_error = |source| HostError::Load {
            path: original.to_owned(),
            source,
        };
        // SAFETY: loading runs the initializers of the library. Plugins are
        // built with the project, and are trusted as much as the engine itself.
        let library = unsafe { Library::new(copy) }.map_err(load_error)?;
        let library: &'static Library = Box::leak(Box::new(library));

        let symbol = T::symbol(crate_name);
        // SAFETY: only the macro that goes with the target defines symbols with
        // this prefix, and they are all of this type.
        let entry = unsafe { library.get::<*const PluginEntry<T::Plugin>>(symbol.as_bytes()) };
        let entry = *entry.map_err(load_error)?;

        // SAFETY: the symbol is a static of a library that is never unloaded.
        // `build_id` is the first field whatever the version of the struct.
        if unsafe { entry.cast::<u64>().read() } != T::BUILD_ID {
            return Err(HostError::IncompatibleBuild(original.to_owned()));
        }
        Ok(Self {
            // SAFETY: same build id, so same definition of `PluginEntry`.
            entry: unsafe { &*entry },
        })
    }

    /// Creates the plugin and asks its id, which runs its code for the first time.
    pub fn create_plugin(&self) -> Result<(&'static str, Box<T::Plugin>), String> {
        catch_panic(|| {
            let plugin = (self.entry.create)();
            (T::manifest(&plugin).id, plugin)
        })
    }
}
