use crate::registrar::LogicRegistrar;

/// The logic half of a feature. It knows nothing about the editor.
pub trait LogicPlugin: Send + Sync {
    /// Who the plugin is, and what it needs.
    fn manifest(&self) -> Manifest;

    /// Declares everything the plugin brings. It may be called several times,
    /// and must not have any other effect.
    ///
    /// # Arguments
    ///
    /// * `registrar` - What the plugin fills.
    fn register(&self, registrar: &mut LogicRegistrar);
}

/// Build it with [`Manifest::new`], so that new fields do not break plugins.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Manifest {
    pub id: &'static str,
    pub version: &'static str,
    /// Plugins that must be active before this one.
    pub dependencies: Vec<&'static str>,
}

impl Manifest {
    /// Describes a plugin that needs no other.
    ///
    /// # Arguments
    ///
    /// * `id` - What identifies the plugin.
    /// * `version` - Its version.
    pub fn new(id: &'static str, version: &'static str) -> Self {
        Self {
            id,
            version,
            dependencies: Vec::new(),
        }
    }

    /// Adds a plugin that this one needs. It only starts once that one is there.
    ///
    /// # Arguments
    ///
    /// * `plugin` - Id of the other plugin.
    pub fn depends_on(mut self, plugin: &'static str) -> Self {
        self.dependencies.push(plugin);
        self
    }
}
