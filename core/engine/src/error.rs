use ecs::{EcsError, ScheduleError};

/// Why plugins could not be installed. The engine is left as it was.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PluginError {
    #[error("two plugins are called `{0}`")]
    DuplicateId(&'static str),
    #[error("plugins depend on each other: {}", .0.join(", "))]
    Cycle(Vec<&'static str>),
    #[error("plugin `{plugin}` panicked during its installation: {message}")]
    Panic {
        plugin: &'static str,
        message: String,
    },
    #[error("resource `{resource}` already belongs to plugin `{owner}`")]
    ResourceConflict {
        resource: &'static str,
        owner: &'static str,
    },
    #[error("plugins `{}` and `{}` were built against different versions of `{definition}`", .plugins[0], .plugins[1])]
    Mismatch {
        definition: &'static str,
        plugins: [&'static str; 2],
    },
    #[error(
        "plugin `{plugin}` and the engine were built against different versions of `{definition}`"
    )]
    Outdated {
        definition: &'static str,
        plugin: &'static str,
    },
    #[error(transparent)]
    Ecs(#[from] EcsError),
    #[error(transparent)]
    Schedule(#[from] ScheduleError),
}

impl PluginError {
    /// Panic of a plugin that did not give its id yet.
    ///
    /// # Arguments
    ///
    /// * `message` - What the plugin said.
    pub(crate) fn unknown(message: String) -> Self {
        Self::Panic {
            plugin: "unknown",
            message,
        }
    }
}
