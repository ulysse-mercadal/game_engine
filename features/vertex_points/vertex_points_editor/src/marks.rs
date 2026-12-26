use editor_api::WorldView;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_editor_types::{Mark, ViewMark};
use scene_types::GlobalTransform;
use vertex_points_types::VertexPoint;

/// Half of the length of the lines of a point, in meters.
const SIZE: f32 = 0.1;

/// Draws the points, that have no mesh, for the user to find them.
pub struct PointMarks;

impl ViewMark for PointMarks {
    fn marks(&self, world: WorldView, _: &[Entity]) -> Vec<Mark> {
        let points = world.query::<(Entity, &VertexPoint, &GlobalTransform)>();
        let marks = points.iter().map(|(entity, _, place)| Mark {
            entity,
            color: None,
            lines: cross(place),
        });
        marks.collect()
    }
}

/// A line along each axis of an object.
///
/// # Arguments
///
/// * `place` - Where the object is.
fn cross(place: &GlobalTransform) -> Vec<[Vec3; 2]> {
    let ends = Vec3::AXES.map(|axis| [-axis, axis].map(|end| end * SIZE));
    let lines = ends.map(|ends| ends.map(|end| place.affine.transform_point3(end)));
    lines.to_vec()
}
