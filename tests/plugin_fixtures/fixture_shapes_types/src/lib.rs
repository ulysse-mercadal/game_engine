//! What the shape plugins share.

use bevy_reflect::Reflect;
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

engine_api::extension_point! {
    /// Kinds of shapes, each one brought by a plugin.
    pub ShapeKinds("fixture.shape_kinds"): dyn ShapeKind
}

/// The second version moves `name`, so that calling an item of the other version
/// would run the wrong function.
pub trait ShapeKind: Send + Sync {
    /// How large it is. Only the second version of the plugin has it.
    #[cfg(second_version)]
    fn area(&self) -> f64;

    /// What it is called.
    fn name(&self) -> &str;
}
