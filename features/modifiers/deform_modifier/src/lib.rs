//! Bends, twists, tapers or stretches a mesh along an axis.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::Vec3;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct DeformPlugin;

export_plugin!(DeformPlugin);

impl LogicPlugin for DeformPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("deform_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Deform>(registrar);
    }
}

/// What happens grows with the distance from the center of the object, along the axis.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.deform")]
pub struct Deform {
    /// What happens to the mesh.
    pub kind: Kind,
    /// The axis of the object that it happens along.
    pub axis: Axis,
    /// From one end to the other, to bend and to twist. In radians.
    pub angle: f32,
    /// To taper and to stretch.
    pub factor: f32,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Twist,
    Bend,
    Taper,
    Stretch,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    X,
    #[default]
    Y,
    Z,
}

impl Default for Deform {
    fn default() -> Self {
        Self {
            kind: Kind::default(),
            axis: Axis::default(),
            angle: 45_f32.to_radians(),
            factor: 0.5,
        }
    }
}

impl Axis {
    /// The axis, then the two others.
    fn order(self) -> [usize; 3] {
        match self {
            Self::X => [0, 1, 2],
            Self::Y => [1, 2, 0],
            Self::Z => [2, 0, 1],
        }
    }
}

impl Modifier for Deform {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let mut mesh = mesh.clone();
        let order = self.axis.order();
        let along = mesh.positions().iter().map(|position| position[order[0]]);
        let low = along.clone().fold(f32::INFINITY, f32::min);
        let length = along.fold(f32::NEG_INFINITY, f32::max) - low;
        if length > 0.0 {
            for position in mesh.positions_mut() {
                let turned = Vec3::from_array(order.map(|axis| position[axis]));
                let moved = self.moved(turned, length);
                for (axis, value) in order.into_iter().zip(moved.to_array()) {
                    position[axis] = value;
                }
            }
        }
        Ok(mesh)
    }
}

impl Deform {
    /// Where a vertex goes. When the mesh is stretched, it gets thinner in the middle,
    /// as much as it gets longer.
    ///
    /// # Arguments
    ///
    /// * `position` - Where the vertex is, with X along the axis.
    /// * `length` - The length of the mesh along the axis.
    fn moved(&self, position: Vec3, length: f32) -> Vec3 {
        let Vec3 { x, y, z } = position;
        let part = x / length;
        match self.kind {
            Kind::Twist => {
                let (sine, cosine) = (part * self.angle).sin_cos();
                Vec3::new(x, y * cosine - z * sine, y * sine + z * cosine)
            }
            Kind::Bend if self.angle.abs() < 1e-5 => position,
            Kind::Bend => {
                let radius = length / self.angle;
                let (sine, cosine) = (part * self.angle).sin_cos();
                let far = radius - y;
                Vec3::new(far * sine, radius - far * cosine, z)
            }
            Kind::Taper => {
                let scale = 1.0 + part * self.factor;
                Vec3::new(x, y * scale, z * scale)
            }
            Kind::Stretch => {
                let scale = 1.0
                    - self.factor * (0.25 - part * part).max(0.0) * 4.0 / (1.0 + self.factor.abs());
                Vec3::new(x * (1.0 + self.factor), y * scale, z * scale)
            }
        }
    }
}
