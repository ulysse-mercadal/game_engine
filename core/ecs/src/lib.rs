//! Entity component system built on sparse sets.
//!
//! Systems declare what they read and write, so accesses are checked once per
//! query and never while iterating.

mod access;
mod bundle;
mod component;
mod components;
mod deferred;
mod entity;
mod error;
mod event;
mod observer;
mod panic;
mod query;
mod resource;
mod schema;
mod storage;
mod tick;
mod type_map;
mod world;

pub use access::Access;
pub use bundle::Bundle;
pub use component::{Component, ComponentDescriptor, MigrationError, Value};
pub use deferred::Deferred;
pub use ecs_derive::Component;
pub use entity::Entity;
pub use error::EcsError;
pub use event::{Event, SubscriptionId};
pub use observer::Lifecycle;
pub use query::{
    Added, Changed, Mut, Query, QueryData, QueryIter, ReadOnlyQueryData, With, Without,
};
pub use resource::Resource;
pub use schema::Schema;
pub use tick::{Tick, Ticks};
pub use world::{CallbackFailure, ComponentStats, World};
