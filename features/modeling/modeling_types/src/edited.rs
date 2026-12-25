use edit_mesh_types::Domain;
use engine_api::ecs::{Entity, Resource, World};
use engine_api::{Command, CommandError};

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

/// The mesh that the user edits, by path. What they hid of it is not drawn.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
#[resource(id = "modeling.mesh_in_edit")]
pub struct MeshInEdit(pub Option<String>);

impl Command for MeshInEdit {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let current = world.resource_mut::<Self>();
        let mut current = current.ok_or_else(|| CommandError::new("the plugin is gone"))?;
        Ok(Box::new(std::mem::replace(&mut *current, *self)))
    }
}
