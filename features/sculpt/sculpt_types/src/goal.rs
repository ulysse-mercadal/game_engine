use crate::{Dab, SculptSurface};
use glam::Vec3;
use std::any::Any;

/// Where a brush brings the vertices, when this needs more than the surface that is sculpted, such as another object.
pub trait SculptGoal: Any + Send + Sync {
    /// Where a vertex should be. `None` if it is right where it is.
    ///
    /// # Arguments
    ///
    /// * `input` - The vertex.
    fn place(&self, input: &GoalInput) -> Option<Vec3>;
}

/// The vertex that a [`SculptGoal`] looks at.
#[derive(Clone, Copy)]
pub struct GoalInput<'a> {
    /// What the user sculpts, as it is now.
    pub surface: &'a SculptSurface,
    pub vertex: u32,
    pub dab: &'a Dab,
}
