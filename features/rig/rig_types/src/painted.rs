use engine_api::ecs::{Entity, Resource};

/// The weights that a view of the editor shows with colors, for the passes that draw them. It is
/// in the settings of the view.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
#[resource(id = "rig.painted_weights")]
pub struct PaintedWeights {
    /// It has a mesh that the user can edit.
    pub object: Entity,
    /// The name of the bone.
    pub bone: String,
}
