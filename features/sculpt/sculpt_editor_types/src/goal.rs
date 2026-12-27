use editor_api::WorldView;
use engine_api::Extensions;
use engine_api::ecs::Entity;
use glam::Affine3A;
use modeling_types::Sculpture;
use sculpt_types::SculptGoal;
use std::sync::Arc;

/// Finds where a brush brings the vertices, before a stroke starts. If that needs something that is not there, such as
/// another object, it is a sentence that says so, to translate.
pub type GoalMaker = fn(&GoalScene) -> Result<Arc<dyn SculptGoal>, &'static str>;

/// The scene when a stroke starts.
#[derive(Clone, Copy)]
pub struct GoalScene<'a> {
    pub world: WorldView<'a>,
    pub extensions: &'a Extensions,
    /// The object that the user sculpts.
    pub object: Entity,
    pub sculpture: &'a Sculpture,
    /// Goes from the world to the space of the mesh.
    pub to_mesh: Affine3A,
    /// What the same brush went toward the last time, for what is still right there not to be prepared again.
    pub last: Option<&'a Arc<dyn SculptGoal>>,
}
