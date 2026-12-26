use crate::LastOperation;
use edit_mesh_types::EditMesh;
use editor_api::WorldView;
use editor_api::ui_kit::tr;
use engine_api::ecs::Value;
use engine_api::{Extension, Extensions, SharedExtension, Task, Tasks};
use mesh_tools_types::Selection;
use modeling_types::{OperationKind, Operations};
use std::sync::Arc;

/// An operation that is done in the background, since it may take a while on a large mesh.
pub struct RunningOperation {
    operation: LastOperation,
    task: Task<Result<Arc<EditMesh>, String>>,
}

impl RunningOperation {
    /// Starts an operation.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the operations.
    /// * `operation` - What to do. Its result is the mesh as it is now.
    ///
    /// # Errors
    ///
    /// Fails if the plugin of the operation is not there.
    pub fn start(world: WorldView, operation: LastOperation) -> Result<Self, String> {
        let kind = find_operation(world, operation.look.id());
        let tasks = world.resource::<Tasks>();
        let (kind, tasks) = kind.zip(tasks).ok_or_else(missing)?;
        let (settings, base) = (operation.settings.clone(), operation.base.clone());
        let before = operation.before.clone();
        let run = move || apply_operation(&kind, &settings, &base, before.as_deref());
        let task = tasks.start(run);
        Ok(Self { operation, task })
    }

    /// What is being done. Its result is the mesh that it started from.
    pub fn operation(&self) -> &LastOperation {
        &self.operation
    }

    /// The new mesh, or why there is none. `None` until it is done. It is only given once.
    pub fn take(&self) -> Option<Result<Arc<EditMesh>, String>> {
        Some(self.task.take()?.unwrap_or_else(Err))
    }

    /// The settings that it was started with.
    pub fn into_settings(self) -> Value {
        self.operation.settings
    }
}

/// An operation, to use it now or in the background. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `id` - The one of its settings.
pub fn find_operation(world: WorldView, id: &str) -> Option<SharedExtension<dyn OperationKind>> {
    let extensions = world.resource::<Extensions>()?;
    let is_one = |kind: &Extension<dyn OperationKind>| {
        kind.call(|kind| kind.descriptor().id == id) == Some(true)
    };
    let found = extensions.get::<Operations>().find(is_one)?;
    Some(found.share())
}

/// Does an operation to a mesh.
///
/// # Arguments
///
/// * `kind` - The operation.
/// * `settings` - Its settings.
/// * `base` - The mesh to start from.
/// * `before` - The mesh whose selection stays, see [`LastOperation::before`]. If the operation worked on everything and
///   made other elements, nothing is selected.
///
/// # Errors
///
/// Fails if the operation cannot be done to this mesh, or stopped working.
pub fn apply_operation(
    kind: &SharedExtension<dyn OperationKind>,
    settings: &Value,
    base: &EditMesh,
    before: Option<&EditMesh>,
) -> Result<Arc<EditMesh>, String> {
    let applied = kind.call(|kind| kind.apply(settings, base));
    let mut mesh = applied
        .ok_or_else(missing)?
        .map_err(|error| tr(&error.to_string()).to_owned())?;
    if !mesh.positions().iter().all(|place| place.is_finite()) {
        return Err(tr("The mesh would be too large").to_owned());
    }
    if let Some(before) = before {
        keep_selection(&mut mesh, before, base);
    }
    Ok(Arc::new(mesh))
}

/// Tells the user that the plugin of an operation is gone.
pub fn missing() -> String {
    tr("The operation is not there anymore").to_owned()
}

/// Gives to a mesh the selection that it had before an operation. One that makes other elements says itself what is
/// selected, unless it worked on everything: then nothing is.
///
/// # Arguments
///
/// * `mesh` - The mesh after the operation.
/// * `before` - The one that has the selection.
/// * `base` - The one that the operation started from.
fn keep_selection(mesh: &mut EditMesh, before: &EditMesh, base: &EditMesh) {
    if before.has_same_faces(mesh) {
        return Selection::of(before).write(mesh);
    }
    if Selection::of(base).vertices.iter().all(|is_on| *is_on) {
        Selection::of_vertices(mesh, |_| false).write(mesh);
    }
}
