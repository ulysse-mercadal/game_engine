use glam::Vec3;
use sculpt_types::{Dab, SculptSample};

/// What a brush does this time for an effect that goes toward something. Below zero for the opposite.
///
/// # Arguments
///
/// * `dab` - Where the brush is.
pub fn rate(dab: &Dab) -> f32 {
    dab.strength * dab.share
}

/// Goes to where the vertex [should be](SculptSample::goal).
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
pub fn to_goal(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let motion = sample.goal.map(|goal| goal - sample.now.position);
    motion.map_or(Vec3::ZERO, |motion| motion * rate(dab).min(1.0))
}

/// How far a brush that adds volume goes this time. Weak strengths are the ones that need the most care, so they are
/// further apart.
///
/// # Arguments
///
/// * `dab` - Where the brush is.
pub fn height(dab: &Dab) -> f32 {
    dab.place.radius * dab.strength * dab.strength.abs() * dab.share
}

/// How far a vertex is from the line that the brush follows, along the surface.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
pub fn across(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let offset = dab.along(sample.now.position - dab.place.center);
    let ahead = dab.along(dab.place.motion).normalize_or_zero();
    offset - ahead * offset.dot(ahead)
}
