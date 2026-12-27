use glam::Vec3;
use sculpt_editor_types::GoalScene;
use sculpt_types::{GoalInput, SculptGoal};
use std::sync::Arc;

/// How many times the smear goes further each time that it touches the surface, since a detail only goes from a vertex to
/// the next one.
pub const PASSES: u32 = 4;

/// The surface without the details of its levels.
struct Flat(Vec<Vec3>);

/// The same, to drag the details along.
struct Dragged(Vec<Vec3>);

/// Brings the vertices to the surface without its details.
///
/// # Arguments
///
/// * `scene` - Has the surface.
///
/// # Errors
///
/// If the surface has no levels to keep details on.
pub fn erase(scene: &GoalScene) -> Result<Arc<dyn SculptGoal>, &'static str> {
    Ok(Arc::new(Flat(flat(scene)?)))
}

/// Gives the vertices the details that are where the brush comes from.
///
/// # Arguments
///
/// * `scene` - Has the surface.
///
/// # Errors
///
/// If the surface has no levels to keep details on.
pub fn smear(scene: &GoalScene) -> Result<Arc<dyn SculptGoal>, &'static str> {
    Ok(Arc::new(Dragged(flat(scene)?)))
}

/// Where the vertices would be without details.
///
/// # Arguments
///
/// * `scene` - Has the surface.
fn flat(scene: &GoalScene) -> Result<Vec<Vec3>, &'static str> {
    let flat = scene.sculpture.without_details();
    flat.ok_or("The mesh needs several levels of detail")
}

impl SculptGoal for Flat {
    fn place(&self, input: &GoalInput) -> Option<Vec3> {
        self.0.get(input.vertex as usize).copied()
    }
}

impl SculptGoal for Dragged {
    fn place(&self, input: &GoalInput) -> Option<Vec3> {
        let GoalInput {
            surface,
            vertex,
            dab,
        } = *input;
        let detail = |vertex: u32| Some(surface.position(vertex) - self.0.get(vertex as usize)?);
        let motion = dab.place.motion;
        let step = motion.length() / PASSES as f32;
        let back = -motion.normalize_or_zero();
        let place = surface.position(vertex);
        let mut sum = Vec3::ZERO;
        let [mut total, mut length] = [0.0; 2];
        for next in surface.neighbors(vertex) {
            let way = surface.position(next) - place;
            let share = way.normalize_or_zero().dot(back).max(0.0);
            sum += detail(next)? * share;
            total += share;
            length += way.dot(back).max(0.0) * share;
        }
        if total <= 0.0 {
            return None;
        }
        let own = detail(vertex)?;
        let part = (step * total / length.max(f32::MIN_POSITIVE)).min(1.0);
        Some(place + (sum / total - own) * part)
    }
}
