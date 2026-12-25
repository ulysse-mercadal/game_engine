//! The operations that plugins bring, and what the last one did.

use crate::state::{Edited, stored};
use edit_mesh_types::{Domain, EditMesh, ReplaceMesh};
use editor_api::ui_kit::tr;
use editor_api::{Commands, WorldView};
use engine_api::ecs::{ComponentDescriptor, Value, World};
use engine_api::{Command, CommandError, Extension, Extensions};
use modeling_editor_types::{
    KeptSettings, OperationEntry, OperationLook, OperationLooks, OperationMenu,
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
    pub fn is_for(&self, selects: Domain) -> bool {
        self.entry.selects.is_none_or(|only| only == selects)
    }

    /// The settings that the operation starts with. `None` if its plugin is gone.
    pub fn settings(&self, world: WorldView, kept: Option<&KeptSettings>) -> Option<Value> {
        let descriptor = descriptor(world, self.look.id())?;
        let mut settings = (descriptor.default_value)().ok()?;
        if let Some(kept) = kept {
            kept.fill(&mut settings, &self.look.kept);
        }
        for (name, value) in &self.entry.preset {
            set(&mut settings, name, value.clone());
        }
        Some(settings)
    }
}

/// Changes a setting, if the operation has it.
pub fn set(settings: &mut Value, name: &str, value: Value) {
    if let Some(field) = settings.get_mut(name) {
        *field = value;
    }
}

/// Every line whose operation is there, in the order of the plugins.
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

fn with_operation<R>(
    world: WorldView,
    id: &str,
    run: impl FnOnce(&dyn OperationKind) -> R,
) -> Option<R> {
    let extensions = world.resource::<Extensions>()?;
    let is_one =
        |it: &Extension<dyn OperationKind>| it.call(|it| it.descriptor().id == id) == Some(true);
    let found = extensions.get::<Operations>().find(is_one)?;
    found.call(run)
}

pub fn descriptor(world: WorldView, id: &str) -> Option<ComponentDescriptor> {
    with_operation(world, id, |operation| operation.descriptor())
}

/// The settings once the user moved the mouse.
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

pub fn apply(
    world: WorldView,
    id: &str,
    settings: &Value,
    mesh: &EditMesh,
) -> Result<Arc<EditMesh>, String> {
    let applied = with_operation(world, id, |it| it.apply(settings, mesh));
    let applied = applied.ok_or_else(|| tr("The operation is not there anymore").to_owned())?;
    let mesh = applied.map_err(|error| error.to_string())?;
    match mesh.positions().iter().all(|place| place.is_finite()) {
        true => Ok(Arc::new(mesh)),
        false => Err(tr("The mesh would be too large").to_owned()),
    }
}

/// What was just done, for the user to change its settings.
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
    pub fn is_current(&self, world: WorldView) -> bool {
        let current = stored(world, &self.path);
        current.is_some_and(|current| Arc::ptr_eq(&current, &self.result))
    }
}

/// Makes the change that the user accepted, and remembers it.
pub fn commit(
    commands: &mut Commands,
    kept: &mut KeptSettings,
    edited: &Edited,
    choice: &Choice,
    settings: Value,
    result: Arc<EditMesh>,
) -> LastOperation {
    let label = choice.entry.label;
    kept.keep(&settings, &choice.look.kept);
    commands.run(tr(label), replace(&edited.path, result.clone()));
    LastOperation {
        look: choice.look.clone(),
        label,
        settings,
        base: edited.mesh.clone(),
        result,
        path: edited.path.clone(),
    }
}

pub fn replace(path: &str, mesh: Arc<EditMesh>) -> ReplaceMesh {
    ReplaceMesh {
        path: path.to_owned(),
        mesh: Some(mesh),
    }
}

/// Tells the user why nothing changed.
pub fn refuse(commands: &mut Commands, label: &str, error: impl Into<String>) {
    commands.run(tr(label), Refused(error.into()));
}

struct Refused(String);

impl Command for Refused {
    fn apply(self: Box<Self>, _: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Err(CommandError::new(self.0))
    }
}
