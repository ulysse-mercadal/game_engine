use crate::Findings;
use edit_mesh_types::Domain;
use engine_api::ecs::{Entity, Resource, World};
use engine_api::{Command, CommandError};
use std::sync::Arc;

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
    pub details: MeshDetails,
    /// What was looked for in the mesh, to draw in color.
    pub findings: Option<Arc<Findings>>,
}

/// What is drawn on the mesh that the user edits, apart from its vertices, its edges and its faces. An edge
/// with several marks has the color of the first one of these that is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshDetails {
    /// The edges where texture coordinates are cut.
    pub seams: bool,
    /// The edges that are never smooth.
    pub sharp_edges: bool,
    /// The edges that a subdivision keeps.
    pub creases: bool,
    /// The edges that a bevel modifier follows.
    pub bevel_weights: bool,
    /// A line where each vertex looks.
    pub vertex_normals: bool,
    /// A line where light sees that each corner of a face looks.
    pub corner_normals: bool,
    /// A line where each face looks.
    pub face_normals: bool,
    /// The length of these lines, in meters.
    pub normal_length: f32,
}

impl Default for MeshDetails {
    fn default() -> Self {
        Self {
            seams: true,
            sharp_edges: true,
            creases: true,
            bevel_weights: true,
            vertex_normals: false,
            corner_normals: false,
            face_normals: false,
            normal_length: 0.1,
        }
    }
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
