//! Entity component system built on sparse sets.

mod component;
mod entity;
mod schema;
mod storage;
mod tick;
mod type_map;

pub use component::{Component, ComponentDescriptor, MigrationError, Value};
pub use ecs_derive::Component;
pub use entity::Entity;
pub use schema::Schema;
pub use tick::{Tick, Ticks};
