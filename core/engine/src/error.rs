use engine_api::ecs::{EcsError, ScheduleError};

/// Why plugins could not be installed. The engine is left as it was.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PluginError {
    #[error("two plugins are called `{0}`")]
    DuplicateId(&'static str),
    #[error("plugins depend on each other: {}", .0.join(", "))]
    Cycle(Vec<&'static str>),
    #[error("plugin `{plugin}` panicked while registering: {message}")]
    Panic {
        plugin: &'static str,
        message: String,
    },
    #[error("resource `{resource}` already belongs to plugin `{owner}`")]
    ResourceConflict {
        resource: &'static str,
        owner: &'static str,
    },
    #[error("plugin `{plugin}` still uses the old definition of component `{component}`")]
    Outdated {
        plugin: &'static str,
        component: &'static str,
    },
    #[error(transparent)]
    Ecs(#[from] EcsError),
    #[error(transparent)]
    Schedule(#[from] ScheduleError),
}
