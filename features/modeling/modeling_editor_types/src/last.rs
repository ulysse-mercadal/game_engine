use crate::OperationLook;
use edit_mesh_types::{EditMesh, StoredMesh};
use editor_api::WorldView;
use engine_api::Assets;
use engine_api::ecs::{Resource, Value};
use std::sync::Arc;

/// What was just done to a mesh, for the user to change its settings. It is in the session, and
/// any panel that does an operation can put its own there.
#[derive(Resource)]
#[resource(id = "modeling_editor.last_operation")]
pub struct LastOperation {
    pub look: OperationLook,
    pub label: &'static str,
    pub settings: Value,
    /// The mesh before it, and after.
    pub base: Arc<EditMesh>,
    pub result: Arc<EditMesh>,
    pub path: String,
}

impl LastOperation {
    /// Whether nothing else changed the mesh since then.
    ///
    /// # Arguments
    ///
    /// * `world` - the scene that has the mesh.
    pub fn is_current(&self, world: WorldView) -> bool {
        let assets = world.resource::<Assets>();
        let mesh = assets
            .as_ref()
            .and_then(|it| it.get::<StoredMesh>(&self.path));
        mesh.is_some_and(|mesh| Arc::ptr_eq(&mesh.0, &self.result))
    }
}
