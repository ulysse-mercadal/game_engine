//! Contract between the engine and its logic plugins.
//!
//! A plugin only depends on this crate, on `_types` crates and on approved
//! external libraries. `_types` crates hold what several plugins share. They
//! are copied into each plugin, so they must not have mutable statics.

mod entry;
mod extension;
mod plugin;
mod registrar;

pub use ecs;
pub use entry::{BUILD_ID, PluginEntry};
pub use extension::{ExtensionPoint, Extensions};
pub use plugin::{LogicPlugin, Manifest};
pub use registrar::{LogicRegistrar, Registration, ResourceSetup};
