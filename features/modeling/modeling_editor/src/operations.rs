//! The operations that plugins bring, and what the last one did.

use crate::outline::outlines;
use crate::state::Edited;
use edit_mesh_types::{Domain, EditMesh, ReplaceMesh};
use editor_api::WorldView;
use editor_api::egui::Pos2;
use editor_api::ui_kit::tr;
use engine_api::Extensions;
use engine_api::ecs::{ComponentDescriptor, Value};
use glam::{Affine3A, Mat3, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{
    CopiedNormal, Cursor, Given, KeptSettings, MeshToolLook, OperationEntry, OperationLook,
    OperationLooks, apply_operation, find_operation,
};
use modeling_types::{Gesture, ObjectSpace, OperationKind, Operations};
use scene_editor_types::{Projection, ToolContext, ToolSettings};
use serde_json::json;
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
        !self.entry.is_for_objects && self.entry.selects.is_none_or(|only| only == selects)
    }

    /// The operation of a tool that a plugin brings. `None` if it does none, or if its plugin is gone.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins bring to the editor.
    /// * `tool` - The tool.
    pub fn of_tool(extensions: &Extensions, tool: &MeshToolLook) -> Option<Self> {
        let operation = tool.operation?;
        let entry = OperationEntry::hidden(tool.label);
        Some(Self {
            look: look(extensions, operation.id)?,
            entry: entry.by_mouse(operation.by_mouse),
        })
    }

    /// The same, for the user to hold it as a tool.
    ///
    /// # Arguments
    ///
    /// * `tool` - The tool.
    #[must_use]
    pub fn as_tool(&self, tool: &MeshToolLook) -> Self {
        let mut choice = self.clone();
        choice.entry.tool = Some(tool.clone());
        choice
    }

    /// The same, with other settings to start with.
    ///
    /// # Arguments
    ///
    /// * `settings` - Their names in the code, and their values.
    #[must_use]
    pub fn with(mut self, settings: &[(&'static str, Value)]) -> Self {
        self.entry.preset.extend_from_slice(settings);
        self
    }

    /// Whether what the user does in the view gives a setting: they do not choose it before.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the setting.
    pub fn is_found(&self, name: &str) -> bool {
        let entry = &self.entry;
        let target = entry.target.map(|target| target.setting().1);
        let mut given = entry.given.iter().map(|(given, _)| *given);
        entry.by_mouse.contains(&name) || target == Some(name) || given.any(|it| it == name)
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

/// What an entry gives to its operation from what the user sees.
///
/// # Arguments
///
/// * `given` - What to give.
/// * `ctx` - Where the user works.
/// * `edited` - The mesh.
/// * `pointer` - Where the mouse is.
pub fn given(given: Given, ctx: &mut ToolContext, edited: &Edited, pointer: Pos2) -> Value {
    let place = &edited.place;
    let to_mesh = place.inverse();
    match given {
        Given::Cursor => {
            let cursor = ctx.session.get_or_default::<Cursor>();
            json!(to_mesh.transform_point3(cursor.0))
        }
        Given::Pointer => {
            let selection = Selection::of(&edited.mesh);
            let depth = match selection.is_empty() {
                true => ctx.session.get_or_default::<Cursor>().0,
                false => place.transform_point3(selection.center(&edited.mesh)),
            };
            let point = ctx.projection.level_with(pointer, depth).unwrap_or(depth);
            json!(to_mesh.transform_point3(point))
        }
        Given::View => json!(axes_of_view(ctx.projection, place)),
        Given::Up => json!(Mat3::from(place.matrix3).transpose() * Vec3::Y),
        Given::Eye => {
            let eye = ctx.projection.eye_place();
            json!(eye.map(|eye| to_mesh.transform_point3(eye)))
        }
        Given::Sight => json!(to_mesh.transform_vector3(ctx.projection.forward())),
        Given::Outlines => {
            let lines = outlines(ctx, place).into_iter();
            let lines = lines.map(|ends| json!({ "points": ends }));
            lines.collect::<Vec<_>>().into()
        }
        Given::Object => {
            let space = ObjectSpace::new(place);
            json!({ "axes": space.axes, "origin": space.origin })
        }
        Given::CopiedNormal => {
            let normal = ctx.session.get_or_default::<CopiedNormal>().0;
            json!(Mat3::from(place.matrix3).transpose() * normal)
        }
        Given::GridStep => ctx
            .session
            .get_or_default::<ToolSettings>()
            .snap
            .distance
            .into(),
    }
}

/// The axes of a view, in a mesh: to the right, up and towards the user.
///
/// # Arguments
///
/// * `projection` - How the view shows the world.
/// * `place` - Where the object of the mesh is.
pub fn axes_of_view(projection: &Projection, place: &Affine3A) -> Mat3 {
    let [x, y, z] = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| projection.direction(axis));
    Mat3::from(place.inverse().matrix3) * Mat3::from_cols(x, y, z).transpose()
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

/// How to show an operation. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `id` - The id of the operation.
pub fn look(extensions: &Extensions, id: &str) -> Option<OperationLook> {
    let mut looks = extensions.get::<OperationLooks>();
    looks.find_map(|look| look.call(|look| (look.id() == id).then(|| look.clone()))?)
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
