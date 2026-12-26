use crate::OperationLook;
use edit_mesh_types::{EditMesh, StoredMesh};
use editor_api::WorldView;
use editor_api::ui_kit::Icon;
use engine_api::Assets;
use engine_api::ecs::{Resource, Value};
use std::sync::Arc;

/// What was just done to a mesh, for the user to change its settings. It is in the session, and
/// any panel that does an operation can put its own there.
#[derive(Resource, Clone)]
#[resource(id = "modeling_editor.last_operation")]
pub struct LastOperation {
    pub look: OperationLook,
    pub label: &'static str,
    pub settings: Value,
    /// The mesh before it, and after.
    pub base: Arc<EditMesh>,
    pub result: Arc<EditMesh>,
    /// The mesh whose selection the result has, when the operation was not for what the user
    /// selected.
    pub before: Option<Arc<EditMesh>>,
    pub path: String,
}

impl LastOperation {
    /// What the user chose to do it, or the one of the operation.
    pub fn icon(&self) -> Icon {
        let mut entries = self.look.entries.iter();
        let entry = entries.find(|entry| entry.label == self.label);
        let icon = entry.and_then(|entry| entry.icon);
        icon.unwrap_or(self.look.settings.icon)
    }

    /// Whether nothing else changed the mesh since then.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene that has the mesh.
    pub fn is_current(&self, world: WorldView) -> bool {
        self.is_now(world, &self.result)
    }

    /// Whether the mesh that was changed is this one now.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene that has the mesh.
    /// * `expected` - The mesh to compare with.
    pub fn is_now(&self, world: WorldView, expected: &Arc<EditMesh>) -> bool {
        let assets = world.resource::<Assets>();
        let mesh = assets
            .as_ref()
            .and_then(|it| it.get::<StoredMesh>(&self.path));
        mesh.is_some_and(|mesh| Arc::ptr_eq(&mesh.0, expected))
    }
}
