use engine::{Engine, PluginError};
use engine_api::{LogicPlugin, Manifest, PluginEntry};

/// Something that plugins are installed in.
pub trait Target {
    type Plugin: ?Sized + 'static;
    /// Changes when the contract of these plugins does, see [`engine_api::BUILD_ID`].
    const BUILD_ID: u64;

    /// Name of the symbol that a library exports, a [`PluginEntry`].
    ///
    /// # Arguments
    ///
    /// * `crate_name` - Name of the crate that the library is built from.
    fn symbol(crate_name: &str) -> String;

    /// What a plugin says about itself.
    ///
    /// # Arguments
    ///
    /// * `plugin` - The plugin to describe.
    fn manifest(plugin: &Self::Plugin) -> Manifest;

    /// Uninstalls the plugins `removed` and installs `added`, or replaces those with
    /// the same id. Nothing changes on error.
    ///
    /// # Arguments
    ///
    /// * `removed` - Ids of the plugins to uninstall.
    /// * `added` - The plugins to install.
    ///
    /// # Errors
    ///
    /// Fails if the target refuses one of the plugins.
    fn replace(
        &mut self,
        removed: &[&str],
        added: Vec<Box<Self::Plugin>>,
    ) -> Result<(), PluginError>;

    /// Uninstalls a plugin, and returns whether it was there.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    fn uninstall(&mut self, id: &str) -> bool;

    /// Whether a plugin is there, active or not.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the plugin.
    fn is_installed(&self, id: &str) -> bool;
}

impl Target for Engine {
    type Plugin = dyn LogicPlugin;
    const BUILD_ID: u64 = engine_api::BUILD_ID;

    fn symbol(crate_name: &str) -> String {
        PluginEntry::symbol(crate_name)
    }

    fn manifest(plugin: &Self::Plugin) -> Manifest {
        plugin.manifest()
    }

    fn replace(
        &mut self,
        removed: &[&str],
        added: Vec<Box<Self::Plugin>>,
    ) -> Result<(), PluginError> {
        self.replace(removed, added)
    }

    fn uninstall(&mut self, id: &str) -> bool {
        self.uninstall(id)
    }

    fn is_installed(&self, id: &str) -> bool {
        self.plugin_state(id).is_some()
    }
}
