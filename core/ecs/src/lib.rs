//! Entity component system built on sparse sets.

mod entity;
mod tick;
mod type_map;

pub use entity::Entity;
pub use tick::{Tick, Ticks};
