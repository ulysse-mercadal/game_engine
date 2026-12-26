//! Lines that the user draws in the scene, to plan something or to explain it.

use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use engine_api::ecs::Component;
use glam::Vec3;

/// Lines drawn by hand, that only the editor shows. They follow their object.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "notes.notes")]
pub struct Notes {
    /// The color of the lines. Linear.
    pub color: Vec3,
    /// The lines.
    pub strokes: Vec<Stroke>,
}

impl Default for Notes {
    fn default() -> Self {
        Self {
            color: Vec3::new(0.024, 0.693, 0.144),
            strokes: Vec::new(),
        }
    }
}

/// A line that goes from point to point.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct Stroke {
    /// The points, relative to the object. The first one is also the last if the line is closed.
    pub points: Vec<Vec3>,
}
