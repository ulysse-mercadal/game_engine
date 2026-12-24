//! What the shape plugins share.

use bevy_reflect::Reflect;
use engine_api::ExtensionPoint;
use engine_api::ecs::Component;

#[cfg(not(second_version))]
#[derive(Component, Reflect, Default)]
#[component(id = "fixture.shape")]
pub struct Shape {
    pub name: String,
    pub frames: u32,
}

/// `frames` moved and `area` appeared, which changes the memory layout.
#[cfg(second_version)]
#[derive(Component, Reflect, Default)]
#[component(id = "fixture.shape")]
pub struct Shape {
    pub area: f64,
    pub frames: u32,
    pub name: String,
}

/// Kinds of shapes, each one brought by a plugin.
pub struct ShapeKinds;

impl ExtensionPoint for ShapeKinds {
    const ID: &'static str = "fixture.shape_kinds";
    type Item = dyn ShapeKind;
}

pub trait ShapeKind: Send + Sync {
    fn name(&self) -> &str;
}
