//! Contract between the engine and its logic plugins.
//!
//! A plugin only depends on this crate, on `_types` crates and on approved
//! external libraries. `_types` crates hold what several plugins share. They
//! are copied into each plugin, so they must not have mutable statics.
//!
//! Values cross the boundary between libraries and are freed on the other side.
//! No crate may define a `#[global_allocator]`: only one library would use it.

/// Entities, components and systems, as plugins may use them. What runs a world is only for
/// those who depend on the `ecs` crate:
///
/// ```compile_fail,E0432
/// use engine_api::ecs::Host;
/// ```
pub mod ecs {
    pub use ::ecs::{
        Access, Added, Bundle, Change, Changed, ChildOf, Component, ComponentDescriptor,
        ComponentSet, ComponentStats, CopiedEntities, Deferred, Definition, EcsError, Entity,
        Event, FnSystem, Inactive, Lifecycle, MigrationError, Moment, Mut, OnTargetDespawn, Phase,
        Prefab, PrefabInstance, PrefabNode, Query, QueryData, QueryIter, ReadOnlyQueryData,
        Relation, RelationRule, Resource, SavedComponent, Scene, SceneNumber, Schema, System,
        SystemConfig, SystemContext, SystemStats, Time, Value, With, Without, World, catch_panic,
        component_from, drop_safely, unique_token, value_of,
    };
}

/// What plugins declared, for the engine that loads them. Plugins have no use for it.
pub mod host {
    pub use crate::registrar::{AddGroup, Registration, Reset, ResourceSetup};
}

mod assets;
mod command;
mod entry;
mod extension;
mod input;
mod launch;
mod plugin;
mod registrar;
mod resource_map;
mod tasks;

pub use assets::{Asset, Assets};
pub use command::{
    Batch, Command, CommandError, Despawn, DespawnAll, Duplicate, EnableComponent, RemoveComponent,
    SetComponent, Spawn, SpawnThen, apply_safely,
};
pub use entry::{BUILD_ID, PluginEntry};
pub use extension::{Extension, ExtensionFailure, ExtensionPoint, Extensions, SharedExtension};
pub use input::{Buttons, Cursor, Gamepad, GamepadButton, Input, Key, Mouse, MouseButton};
pub use launch::Launch;
pub use plugin::{LogicPlugin, Manifest};
pub use registrar::LogicRegistrar;
pub use resource_map::ResourceMap;
pub use tasks::{Task, Tasks};
