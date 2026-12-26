use super::{MAX_SIDES, Placement, Shape};
use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use glam::{Vec2, Vec3};
use modeling_types::{Operation, OperationError};
use std::f32::consts::TAU;

/// Adds a closed knot, to try materials and modifiers on a shape that bends everywhere.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.add_knot")]
pub struct AddKnot {
    /// From the center to the middle of the knot, in meters.
    pub radius: f32,
    /// The radius of the tube, in meters.
    pub thickness: f32,
    /// How many times it goes around the center.
    pub turns: u32,
    /// How many times it goes through the middle. If a number above 1 divides both this one and the
    /// turns, the tube goes several times over the same line.
    pub loops: u32,
    /// How many parts there are along the tube.
    pub segments: u32,
    /// How many sides the tube has.
    pub sides: u32,
    /// Where it goes in the mesh.
    pub at: Placement,
}

impl Default for AddKnot {
    fn default() -> Self {
        Self {
            radius: 0.5,
            thickness: 0.1,
            turns: 2,
            loops: 3,
            segments: 128,
            sides: 12,
            at: Placement::default(),
        }
    }
}

/// How far from the middle of the knot its line goes, as a part of the radius.
const REACH: f32 = 0.45;
const MOST_TURNS: u32 = 20;

impl Operation for AddKnot {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let [segments, sides] = [self.segments, self.sides].map(|it| it.clamp(3, MAX_SIDES));
        let line: Vec<_> = (0..segments)
            .map(|step| self.place(step, segments))
            .collect();
        let frames = frames(&line);
        let mut shape = Shape::default();
        for (place, [side, up]) in line.iter().zip(frames) {
            for step in 0..sides {
                let (sine, cosine) = (step as f32 / sides as f32 * TAU).sin_cos();
                shape.vertex(place + (side * cosine + up * sine) * self.thickness);
            }
        }
        for step in 0..segments {
            for side in 0..sides {
                let corners = [(0, 0), (0, 1), (1, 1), (1, 0)];
                shape.face(corners.map(|(along, around)| {
                    let (step, side) = (step + along, side + around);
                    let vertex = step % segments * sides + side % sides;
                    let place = Vec2::new(step as f32, side as f32);
                    (vertex, place / Vec2::new(segments as f32, sides as f32))
                }));
            }
        }
        shape.add_to(mesh, self.at)
    }
}

impl AddKnot {
    /// A point of the line in the middle of the tube.
    ///
    /// # Arguments
    ///
    /// * `step` - The number of the point.
    /// * `count` - How many points the line has.
    fn place(&self, step: u32, count: u32) -> Vec3 {
        let [turns, loops] = [self.turns, self.loops].map(|it| it.clamp(1, MOST_TURNS) as f32);
        let part = step as f32 / count as f32 * TAU;
        let (height, out) = (part * loops).sin_cos();
        let (sine, cosine) = (part * turns).sin_cos();
        let radius = 1.0 + REACH * out;
        Vec3::new(cosine * radius, height * REACH, -sine * radius) * self.radius
    }
}

/// Two directions across a closed line at each of its points, that turn as little as they can. They
/// end as they start.
///
/// # Arguments
///
/// * `line` - The points of the line.
fn frames(line: &[Vec3]) -> Vec<[Vec3; 2]> {
    let count = line.len();
    let along = |step: usize| {
        let along = line[(step + 1) % count] - line[(step + count - 1) % count];
        along.normalize_or(Vec3::X)
    };
    let first = along(0).any_orthonormal_vector();
    let next = |side: &mut Vec3, step: usize| {
        *side = (*side - along(step % count) * side.dot(along(step % count))).normalize_or(first);
        Some(*side)
    };
    let mut sides: Vec<_> = (0..=count).scan(first, next).collect();
    let last = sides.pop().unwrap_or(first);
    let missing = last.dot(along(0).cross(first)).atan2(last.dot(first));
    let frames = sides.into_iter().enumerate().map(|(step, side)| {
        let up = along(step).cross(side);
        let (sine, cosine) = (-missing * step as f32 / count as f32).sin_cos();
        [side * cosine + up * sine, up * cosine - side * sine]
    });
    frames.collect()
}
