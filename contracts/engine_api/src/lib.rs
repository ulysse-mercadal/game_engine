//! Contract between the engine and its logic plugins.
//!
//! A plugin only depends on this crate, on `_types` crates and on approved
//! external libraries. `_types` crates hold what several plugins share. They
//! are copied into each plugin, so they must not have mutable statics.
//!
//! Values cross the boundary between libraries and are freed on the other side.
//! No crate may define a `#[global_allocator]`: only one library would use it.

mod assets;
mod command;
mod entry;
mod extension;
mod input;
mod plugin;
mod registrar;
mod resource_map;
mod tasks;

pub use assets::{Asset, Assets};
pub use command::{
    Batch, Command, CommandError, Despawn, DespawnAll, Duplicate, EnableComponent, RemoveComponent,
    SetComponent, Spawn, SpawnThen, apply_safely,
};
pub use ecs;
pub use entry::{BUILD_ID, PluginEntry};
pub use extension::{Extension, ExtensionFailure, ExtensionPoint, Extensions, SharedExtension};
pub use input::{Buttons, Cursor, Gamepad, GamepadButton, Input, Key, Mouse, MouseButton};
pub use plugin::{LogicPlugin, Manifest};
pub use registrar::{AddGroup, LogicRegistrar, Registration, Reset, ResourceSetup};
pub use resource_map::ResourceMap;
pub use tasks::{Task, Tasks};
