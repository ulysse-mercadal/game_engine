//! Entity component system built on sparse sets.
//!
//! Systems declare what they read and write, so accesses are checked once per
//! query and never while iterating.
//!
//! The crate also names itself `ecs`, so that the derive macros work inside of it.

extern crate self as ecs;

mod access;
mod activity;
mod bundle;
mod component;
mod components;
mod copy;
mod deferred;
mod entity;
mod error;
mod event;
mod groups;
mod observer;
mod panic;
mod persist;
mod prefab;
mod query;
mod relation;
mod resource;
mod scene;
mod schedule;
mod schema;
mod shorten;
mod snapshot;
mod storage;
mod system;
mod tick;
mod type_map;
mod world;

pub use access::Access;
pub use activity::Inactive;
pub use bundle::Bundle;
pub use component::{
    Component, ComponentDescriptor, MigrationError, Value, component_from, value_of,
};
pub use components::PreparedComponents;
pub use copy::CopiedEntities;
pub use deferred::Deferred;
pub use ecs_derive::{Component, Event, Resource, unique_token};
pub use entity::Entity;
pub use error::EcsError;
pub use event::{Event, SubscriptionId};
pub use groups::{ComponentSet, GroupId};
pub use observer::Lifecycle;
pub use panic::{catch_panic, drop_safely};
pub use prefab::{Change, Prefab, PrefabInstance, PrefabNode, SavedComponent};
pub use query::{
    Added, Changed, Mut, Query, QueryData, QueryIter, ReadOnlyQueryData, With, Without,
};
pub use relation::{ChildOf, OnTargetDespawn, Relation, RelationRule};
pub use resource::Resource;
pub use scene::{Scene, SceneNumber};
pub use schedule::{
    FixedStep, Phase, Schedule, ScheduleError, SystemConfig, SystemFailure, SystemId, SystemStats,
    Time,
};
pub use schema::{Definition, Schema};
pub use snapshot::Snapshot;
pub use system::{FnSystem, System, SystemContext};
pub use tick::Moment;
pub use world::{CallbackFailure, ComponentStats, Host, World};
