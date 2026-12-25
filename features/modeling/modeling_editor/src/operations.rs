//! The operations that plugins bring, and what the last one did.

use edit_mesh_types::{Domain, EditMesh, ReplaceMesh};
use editor_api::WorldView;
use editor_api::ui_kit::tr;
use engine_api::Extensions;
use engine_api::ecs::{ComponentDescriptor, Value};
use modeling_editor_types::{
    KeptSettings, OperationEntry, OperationLook, OperationLooks, OperationMenu, apply_operation,
    find_operation,
};
use modeling_types::{Gesture, OperationKind, Operations};
use std::collections::HashSet;
use std::sync::Arc;

/// A line of a menu, with the operation that it starts.
#[derive(Clone)]
pub struct Choice {
    pub look: OperationLook,
    pub entry: OperationEntry,
}

impl Choice {
    /// Whether it can start while the user selects these elements.
    ///
    /// # Arguments
    ///
    /// * `selects` - The kind of the elements.
    pub fn is_for(&self, selects: Domain) -> bool {
        self.entry.selects.is_none_or(|only| only == selects)
    }

    /// The settings that the operation starts with. `None` if its plugin is gone.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the operations.
    /// * `kept` - What the user chose the last times.
    pub fn settings(&self, world: WorldView, kept: Option<&KeptSettings>) -> Option<Value> {
        let descriptor = descriptor(world, self.look.id())?;
        self.look.first_settings(&descriptor, &self.entry, kept)
    }
}

/// Changes a setting, if the operation has it.
///
/// # Arguments
///
/// * `settings` - The settings.
/// * `name` - The name of the setting.
/// * `value` - Its new value.
pub fn set(settings: &mut Value, name: &str, value: Value) {
    if let Some(field) = settings.get_mut(name) {
        *field = value;
    }
}

/// Every line whose operation is there, in the order of the plugins.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `extensions` - What the plugins bring to the editor.
pub fn choices(world: WorldView, extensions: &Extensions) -> Vec<Choice> {
    let known = |operations: &Extensions| -> HashSet<&'static str> {
        let operations = operations.get::<Operations>();
        let ids = operations.filter_map(|it| it.call(|it| it.descriptor().id));
        ids.collect()
    };
    let known = world.resource::<Extensions>().map(|it| known(&it));
    let known = known.unwrap_or_default();
    let looks = extensions.get::<OperationLooks>();
    let looks = looks.filter_map(|look| look.call(OperationLook::clone));
    let choices = looks.filter(|look| known.contains(look.id()));
    let choices = choices.flat_map(|look| {
        let entries = look.entries.clone().into_iter();
        entries.map(move |entry| Choice {
            look: look.clone(),
            entry,
        })
    });
    choices.collect()
}

/// The menus of these lines, in order.
///
/// # Arguments
///
/// * `choices` - The lines.
pub fn menus(choices: &[Choice]) -> Vec<&'static OperationMenu> {
    let mut menus: Vec<&'static OperationMenu> = Vec::new();
    for menu in choices.iter().filter_map(|choice| choice.entry.menu) {
        if !menus.iter().any(|known| known.id == menu.id) {
            menus.push(menu);
        }
    }
    menus.sort_by_key(|menu| menu.order);
    menus
}

/// Does something with an operation. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `id` - The id of the operation.
/// * `run` - What to do with it.
fn with_operation<R>(
    world: WorldView,
    id: &str,
    run: impl FnOnce(&(dyn OperationKind + 'static)) -> R,
) -> Option<R> {
    find_operation(world, id)?.call(run)
}

/// What an operation has for settings. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `id` - The id of the operation.
pub fn descriptor(world: WorldView, id: &str) -> Option<ComponentDescriptor> {
    with_operation(world, id, |operation| operation.descriptor())
}

/// The settings of an operation once the user moved the mouse.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `id` - The id of the operation.
/// * `settings` - The settings before the movement.
/// * `mesh` - The mesh before the operation.
/// * `gesture` - The movement, in the mesh.
///
/// # Errors
///
/// Fails if the plugin of the operation is gone, or if the operation cannot follow this
/// gesture.
pub fn follow(
    world: WorldView,
    id: &str,
    settings: &Value,
    mesh: &EditMesh,
    gesture: &Gesture,
) -> Result<Value, String> {
    let followed = with_operation(world, id, |it| it.follow(settings, mesh, gesture));
    followed.unwrap_or_else(|| Err(tr("The operation is not there anymore").to_owned()))
}

/// Does an operation on a mesh, and returns the result.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `id` - The id of the operation.
/// * `settings` - The settings of the operation.
/// * `mesh` - The mesh, which stays as it is.
///
/// # Errors
///
/// Fails if the plugin of the operation is gone, or if the operation cannot be done.
pub fn apply(
    world: WorldView,
    id: &str,
    settings: &Value,
    mesh: &EditMesh,
) -> Result<Arc<EditMesh>, String> {
    let kind = find_operation(world, id);
    let kind = kind.ok_or_else(|| tr("The operation is not there anymore").to_owned())?;
    apply_operation(&kind, settings, mesh, None)
}

/// The change that puts a mesh in place of another.
///
/// # Arguments
///
/// * `path` - The file of the mesh.
/// * `mesh` - The new one.
pub fn replace(path: &str, mesh: Arc<EditMesh>) -> ReplaceMesh {
    ReplaceMesh {
        path: path.to_owned(),
        mesh: Some(mesh),
    }
}
