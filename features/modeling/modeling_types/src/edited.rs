use edit_mesh_types::Domain;
use engine_api::ecs::{Entity, Resource};

/// The mesh that the user edits in a view of the editor, for the passes that draw its
/// vertices, its edges and its faces. It is in the settings of the view.
#[derive(Resource, Clone, Debug, PartialEq)]
#[resource(id = "modeling.edited_mesh")]
pub struct EditedMesh {
    /// It has an [`EditableMesh`](edit_mesh_types::EditableMesh).
    pub object: Entity,
    /// What the user selects.
    pub selects: Domain,
    /// Shows what is behind the surface too.
    pub sees_through: bool,
    /// Pixels in a point of the screen, to draw lines and vertices as large everywhere.
    pub scale: f32,
}
