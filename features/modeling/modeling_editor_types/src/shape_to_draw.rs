use engine_api::ecs::{Resource, Value};

/// The shape that the user draws in the view with the [`MeshTool`](crate::MeshTool) that
/// [draws shapes](crate::MeshToolLook::draws_shapes). It is in the session.
#[derive(Resource, Clone, Debug, PartialEq)]
#[resource(id = "modeling.shape_to_draw")]
pub struct ShapeToDraw {
    /// What the user reads for the shape, in English.
    pub label: &'static str,
    /// The operation that adds it, such as `mesh.add_cube`.
    pub kind: &'static str,
    /// The settings of the operation.
    pub settings: Value,
}
