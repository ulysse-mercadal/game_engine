#![allow(dead_code)]

use bevy_reflect::Reflect;
use ecs::Component;

#[derive(Component, Reflect, Default, Clone, Copy, Debug, PartialEq)]
#[component(id = "test.position")]
pub struct Position(pub f32);

#[derive(Component, Reflect, Default, Clone, Copy, Debug, PartialEq)]
#[component(id = "test.velocity")]
pub struct Velocity(pub f32);

#[derive(Component, Reflect, Default, Clone, Debug, PartialEq)]
#[component(id = "test.name")]
pub struct Name(pub String);
