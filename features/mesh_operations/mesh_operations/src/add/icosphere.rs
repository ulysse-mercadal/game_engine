use super::{Placement, Shape};
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use glam::{Vec2, Vec3};
use modeling_types::{Operation, OperationError};
use std::collections::HashMap;
use std::f32::consts::TAU;

/// A ball with 7 cuts has more than 300,000 triangles.
const MOST_CUTS: u32 = 7;

/// Adds a ball made of triangles, that are almost the same everywhere.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_icosphere")]
pub struct AddIcosphere {
    /// From the center to the surface, in meters.
    pub radius: f32,
    /// How many times each of the 20 first triangles is cut in 4.
    pub cuts: u32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddIcosphere {
    fn default() -> Self {
        Self {
            radius: 0.5,
            cuts: 2,
            at: Placement::default(),
        }
    }
}

impl Operation for AddIcosphere {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let steps = 1 << self.cuts.min(MOST_CUTS);
        let mut shape = Shape::default();
        let mut known = HashMap::new();
        for (index, corners) in first_triangles().into_iter().enumerate() {
            let place = |right: u32, up: u32| {
                let [right, up] = [right, up].map(|it| it as f32 / steps as f32);
                let mixed = |[a, b, c]: [Vec3; 3]| a + (b - a) * right + (c - a) * up;
                mixed(corners).normalize()
            };
            let uv = |right: u32, up: u32| on_net(index, right, up, steps);
            let mut corner = |right: u32, up: u32| {
                let place = place(right, up);
                let key = (place * 1e4).round().as_ivec3();
                let vertex = known.entry(key);
                let vertex = vertex.or_insert_with(|| shape.vertex(place * self.radius));
                (*vertex, uv(right, up))
            };
            let rows = (0..steps).flat_map(|up| (0..steps - up).map(move |right| (right, up)));
            let mut faces = Vec::new();
            for (right, up) in rows {
                let [next, above] = [corner(right + 1, up), corner(right, up + 1)];
                faces.push([corner(right, up), next, above]);
                if right + up + 1 < steps {
                    faces.push([next, corner(right + 1, up + 1), above]);
                }
            }
            faces.into_iter().for_each(|face| shape.face(face));
        }
        shape.add_to(mesh, self.at)
    }
}

/// The 20 triangles of the shape that a ball is made from: 5 around the top, 5 below them, 5 between
/// those, and 5 around the bottom. Each one starts with the two corners of its horizontal side.
fn first_triangles() -> Vec<[Vec3; 3]> {
    let height = 0.2_f32.sqrt();
    let ring = |step: usize, height: f32, turn: f32| {
        let (sine, cosine) = ((step as f32 + turn) * TAU / 5.0).sin_cos();
        let radius = 2.0 * 0.2_f32.sqrt();
        Vec3::new(cosine * radius, height, -sine * radius)
    };
    let high = |step: usize| ring(step, height, 0.0);
    let low = |step: usize| ring(step, -height, 0.5);
    let rows: [&dyn Fn(usize) -> [Vec3; 3]; 4] = [
        &|step| [high(step), high(step + 1), Vec3::Y],
        &|step| [high(step + 1), high(step), low(step)],
        &|step| [low(step), low(step + 1), high(step + 1)],
        &|step| [low(step + 1), low(step), Vec3::NEG_Y],
    ];
    let triangles = rows.iter().flat_map(|row| (0..5).map(row));
    triangles.collect()
}

/// Where a point of a triangle is on the texture. The triangles are side by side, as when the shape
/// is unfolded.
///
/// # Arguments
///
/// * `triangle` - The number of the triangle.
/// * `right` - How many steps the point is from the first corner to the second one.
/// * `up` - How many steps it is towards the third corner.
/// * `steps` - How many steps each side has.
fn on_net(triangle: usize, right: u32, up: u32, steps: u32) -> Vec2 {
    /// The width and the height of the net, in halves of a side and in rows.
    const NET: Vec2 = Vec2::new(11.0, 3.0);
    let step = (triangle % 5) as f32 * 2.0;
    let [first, second, third] = match triangle / 5 {
        0 => [(step, 1.0), (step + 2.0, 1.0), (step + 1.0, 0.0)],
        1 => [(step + 2.0, 1.0), (step, 1.0), (step + 1.0, 2.0)],
        2 => [(step + 1.0, 2.0), (step + 3.0, 2.0), (step + 2.0, 1.0)],
        _ => [(step + 3.0, 2.0), (step + 1.0, 2.0), (step + 2.0, 3.0)],
    }
    .map(Vec2::from);
    let [right, up] = [right, up].map(|it| it as f32 / steps as f32);
    (first + (second - first) * right + (third - first) * up) / NET
}
