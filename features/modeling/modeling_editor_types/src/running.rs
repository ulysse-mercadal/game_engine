use crate::LastOperation;
use edit_mesh_types::{Domain, EditMesh};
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

    /// What was done, for its settings to be changed.
    ///
    /// # Arguments
    ///
    /// * `result` - The new mesh.
    pub fn into_last(self, result: Arc<EditMesh>) -> LastOperation {
        LastOperation {
            result,
            ..self.operation
        }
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
/// * `before` - The mesh whose selection stays, see [`LastOperation::before`].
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
        .map_err(|error| error.to_string())?;
    if !mesh.positions().iter().all(|place| place.is_finite()) {
        return Err(tr("The mesh would be too large").to_owned());
    }
    if let Some(before) = before.filter(|before| has_same_elements(before, &mesh)) {
        Selection::of(before).write(&mut mesh);
    }
    Ok(Arc::new(mesh))
}

/// Tells the user that the plugin of an operation is gone.
fn missing() -> String {
    tr("The operation is not there anymore").to_owned()
}

/// Whether the selection of a mesh makes sense in the other. An operation that cuts the mesh
/// says itself what is selected.
///
/// # Arguments
///
/// * `a` - A mesh.
/// * `b` - The other one.
fn has_same_elements(a: &EditMesh, b: &EditMesh) -> bool {
    let domains = [Domain::Vertex, Domain::Edge, Domain::Face];
    domains.iter().all(|it| a.count(*it) == b.count(*it))
}
