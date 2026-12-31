//! Turns the outline of a mesh around an axis, to make a vase or a spring.

mod outline;

use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, LARGEST, MeshBuilder, Mix};
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use glam::{Quat, Vec3};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};
use outline::outline;
use std::f32::consts::TAU;

#[derive(Default)]
struct ScrewPlugin;

export_plugin!(ScrewPlugin);

impl LogicPlugin for ScrewPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("screw_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<Screw>(registrar);
    }
}

/// Edges that have a face on both sides are not a part of the outline, and faces are left out.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.screw")]
pub struct Screw {
    /// The axis of the object to turn around.
    pub axis: Axis,
    /// In radians.
    pub angle: f32,
    /// How many parts there are from the start to the end.
    pub steps: u32,
    /// How far it goes along the axis.
    pub height: f32,
    /// Turns the faces to the other side.
    pub flips: bool,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    X,
    #[default]
    Y,
    Z,
}

impl Axis {
    fn direction(self) -> Vec3 {
        match self {
            Self::X => Vec3::X,
            Self::Y => Vec3::Y,
            Self::Z => Vec3::Z,
        }
    }
}

impl Default for Screw {
    fn default() -> Self {
        Self {
            axis: Axis::Y,
            angle: TAU,
            steps: 16,
            height: 0.0,
            flips: false,
        }
    }
}

impl Modifier for Screw {
    /// After a full turn without any height, the last step is the first one. Without
    /// any height, a vertex on the axis turns on itself and stays a single one.
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let steps = self.steps.max(1);
        let edges = outline(mesh);
        let elements = edges.len().max(mesh.count(Domain::Vertex));
        if elements.max(1).saturating_mul(steps as usize) > LARGEST {
            return Err(ModifierError::too_large());
        }
        let axis = self.axis.direction();
        let is_closed = (self.angle.abs() - TAU).abs() < 1e-4 && self.height == 0.0 && steps > 2;
        let mut builder = MeshBuilder::new(mesh);
        let mut rings: Vec<Vec<u32>> = Vec::new();
        for step in 0..=steps {
            if is_closed && step == steps {
                rings.push(rings[0].clone());
                break;
            }
            let part = step as f32 / steps as f32;
            let turn = Quat::from_axis_angle(axis, self.angle * part);
            let moved = axis * (self.height * part);
            let ring = (0..mesh.count(Domain::Vertex) as u32).map(|vertex| {
                let place = mesh.position(vertex);
                let is_on_axis = place.reject_from_normalized(axis).length() < 1e-5;
                match rings.first() {
                    Some(first) if is_on_axis && self.height == 0.0 => first[vertex as usize],
                    _ => builder.vertex(turn * place + moved, Mix::copy(vertex)),
                }
            });
            rings.push(ring.collect());
        }
        for ring in rings.windows(2) {
            for (edge, ends) in &edges {
                let [a, b] = ends.map(|end| end as usize);
                builder.edge([ring[0][a], ring[0][b]], Mix::copy(*edge));
                builder.edge([ring[1][a], ring[1][b]], Mix::copy(*edge));
                let mut corners = [ring[0][a], ring[0][b], ring[1][b], ring[1][a]];
                if self.flips != (self.angle < 0.0) {
                    corners.reverse();
                }
                let corners = corners.map(|vertex| (vertex, Mix::nothing()));
                builder.face(corners, Mix::nothing());
            }
        }
        Ok(builder.finish())
    }
}
