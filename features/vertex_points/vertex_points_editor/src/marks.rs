use editor_api::WorldView;
use engine_api::ecs::Entity;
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
        let marks = points.iter();
        let marks = marks.map(|(entity, _, place)| Mark::cross(entity, place, SIZE));
        marks.collect()
    }
}
