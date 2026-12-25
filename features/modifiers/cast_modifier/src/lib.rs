//! Brings a mesh closer to a simple shape.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct CastPlugin;

export_plugin!(CastPlugin);

impl LogicPlugin for CastPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("cast_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Cast>(registrar);
    }
}

/// Moves the vertices towards a shape around the center of the object.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.cast")]
pub struct Cast {
    /// Where the vertices go.
    pub shape: Shape,
    /// How far they go, from 0 to 1. More goes past the shape.
    pub factor: f32,
    /// The size of the mesh without it.
    pub radius: Option<f32>,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Sphere,
    /// Around the vertical axis.
    Cylinder,
    Box,
}

impl Default for Cast {
    fn default() -> Self {
        Self {
            shape: Shape::default(),
            factor: 0.5,
            radius: None,
        }
    }
}

impl Modifier for Cast {
    /// A vertex in the middle has no side to go to, and stays.
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let distances = mesh.positions().iter().map(|it| self.distance(*it));
        let average = distances.sum::<f32>() / mesh.positions().len().max(1) as f32;
        let radius = self.radius.unwrap_or(average);
        let mut mesh = mesh.clone();
        for position in mesh.positions_mut() {
            let distance = self.distance(*position);
            if distance > 1e-6 {
                let across = self.across(*position);
                let target = *position - across + across * (radius / distance);
                *position += (target - *position) * self.factor;
            }
        }
        Ok(mesh)
    }
}

impl Cast {
    /// The part of a position that the shape changes.
    ///
    /// # Arguments
    ///
    /// * `position` - The position.
    fn across(&self, position: Vec3) -> Vec3 {
        match self.shape {
            Shape::Cylinder => position.with_y(0.0),
            Shape::Sphere | Shape::Box => position,
        }
    }

    /// How far a position is from the center, measured so that the whole shape is at
    /// the same distance.
    ///
    /// # Arguments
    ///
    /// * `position` - The position.
    fn distance(&self, position: Vec3) -> f32 {
        match self.shape {
            Shape::Box => position.abs().max_element(),
            Shape::Sphere | Shape::Cylinder => self.across(position).length(),
        }
    }
}
