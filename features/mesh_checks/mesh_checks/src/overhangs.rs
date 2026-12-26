use crate::badness;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::angle_between;
use modeling_types::{Findings, MeshCheck, OperationError};

/// Finds the faces that look down, which a 3D printer cannot make without a support.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
#[component(id = "check.overhangs")]
pub struct Overhangs {
    /// How far from straight down a face can look and still be found, in degrees.
    pub angle: f32,
    /// The axis of the world that goes up.
    pub up: Axis,
}

/// An axis of the world.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Axis {
    X,
    #[default]
    Y,
    Z,
}

impl Default for Overhangs {
    fn default() -> Self {
        Self {
            angle: 45.0,
            up: Axis::Y,
        }
    }
}

impl MeshCheck for Overhangs {
    fn find(&self, mesh: &EditMesh) -> Result<Findings, OperationError> {
        /// A chamfer at the limit does not hang, even if it is turned and its angle is rounded.
        const MARGIN: f32 = 0.01;
        let down = -Vec3::AXES[self.up as usize];
        let faces = 0..mesh.count(Domain::Face) as u32;
        let values = faces.map(|face| {
            let normal = mesh.face_normal(face);
            let from_down = angle_between(normal, down).to_degrees();
            match normal == Vec3::ZERO {
                true => 0.0,
                false => badness(-from_down, MARGIN - self.angle, 0.0),
            }
        });
        Ok(Findings {
            domain: Domain::Face,
            values: values.collect(),
        })
    }
}
