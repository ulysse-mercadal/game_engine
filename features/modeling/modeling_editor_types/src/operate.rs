//! The actions that do an operation of a plugin.

use crate::running::missing;
use crate::{
    LastOperation, MeshToChange, OperationLook, OperationLooks, apply_operation, find_operation,
    menus,
};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, ReplaceMesh, names};
use editor_api::ui_kit::tr;
use editor_api::{
    Action, ActionContext, ActionError, ActionKind, ActionSettings, Prepared, WorldView,
    check_values,
};
use engine_api::ecs::{ChildOf, Component, ComponentDescriptor, Entity, Resource, Value};
use engine_api::{Assets, Batch, Extensions, Spawn, Task};
use mesh_tools_types::Selection;
use modeling_types::{Operations, free_path};
use scene_types::{Name, Transform};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

/// Changes a mesh with an operation: moves what is selected, extrudes, cuts, fills, removes, selects
/// something else, unfolds the texture coordinates. Most of them work on the selected vertices, edges
/// or faces, so select them first. The answer tells how many elements the mesh has then.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.operate")]
pub struct Operate {
    /// What has the mesh, or the last selected object. It needs a mesh that can be edited.
    pub object: Option<Entity>,
    /// The operation, such as `mesh.extrude`.
    pub kind: String,
    /// The settings of the operation. Places and distances are those of the mesh, not of the world.
    pub settings: ActionSettings,
    /// The numbers of the faces to work on, instead of what is selected. What is selected then stays
    /// so, unless the operation adds or removes elements.
    pub faces: Option<Vec<u32>>,
    /// Works on the whole mesh, instead of what is selected. What is hidden is shown again. If the operation makes other
    /// elements, nothing is selected then. It does not go with `faces`.
    pub is_whole: bool,
    /// The version that `mesh.read` gave, when the settings have numbers of vertices, edges or
    /// faces: nothing is done if they are not the same ones anymore.
    pub version: Option<String>,
}

impl Action for Operate {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        MeshToChange::of(ctx, self.object).map(drop)
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let target = MeshToChange::of(ctx, self.object).ok()?;
        target.check_version(self.version.as_deref()).ok()?;
        let ready = ctx.session.get::<ReadyOperation>();
        if ready.is_some_and(|ready| ready.is_for(self, &target.mesh)) {
            return None;
        }
        let (_, settings) = described(ctx, &self.kind, &self.settings.0).ok()?;
        let before = self.keeps_selection().then(|| target.mesh.clone());
        if self.is_whole && self.faces.is_some() {
            return None;
        }
        let ready = Unready {
            action: self.clone(),
            base: match self.is_whole {
                true => None,
                false => Some(self.base(&target.mesh).ok()?),
            },
            mesh: target.mesh,
        };
        ready.compute(ctx, settings, before)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let target = MeshToChange::of(ctx, self.object)?;
        target.check_version(self.version.as_deref())?;
        let (look, settings) = described(ctx, &self.kind, &self.settings.0)?;
        let ready = ctx.session.remove::<ReadyOperation>();
        let ready = ready.filter(|ready| ready.is_for(&self, &target.mesh));
        let before = self.keeps_selection().then(|| target.mesh.clone());
        let (base, result) = match ready {
            Some(ready) => (ready.base, ready.result.map_err(ActionError::new)?),
            None => {
                let base = self.base(&target.mesh)?;
                let result = apply(ctx.world, &self.kind, &settings, &base, before.as_deref())?;
                (base, result)
            }
        };
        let last = LastOperation {
            label: label_of(&look, &settings),
            look,
            settings,
            base,
            result,
            before,
            path: target.path,
        };
        done(ctx, last);
        Ok(())
    }

    fn kinds(ctx: &ActionContext) -> Vec<ActionKind> {
        kinds(ctx, |_| true)
    }
}

impl Operate {
    /// Whether what is selected stays so, as the operation does not work on it.
    fn keeps_selection(&self) -> bool {
        self.is_whole || self.faces.is_some()
    }

    /// The mesh that the operation starts from.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh of the object.
    ///
    /// # Errors
    ///
    /// Fails if the mesh does not have one of the faces, or if there are faces for an operation on the whole mesh.
    fn base(&self, mesh: &Arc<EditMesh>) -> Result<Arc<EditMesh>, ActionError> {
        if self.is_whole && self.faces.is_some() {
            return Err(ActionError::new(tr(
                "Choose the whole mesh or some faces, not both",
            )));
        }
        match self.is_whole {
            true => Ok(Arc::new(all_selected(mesh))),
            false => base_of(mesh, self.faces.as_deref()),
        }
    }
}

/// Adds an object with a new mesh: a cube, a sphere, a plane or another simple shape, to model from.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh.add")]
pub struct AddMesh {
    /// The shape, such as `mesh.add_cube`.
    pub kind: String,
    /// The settings of the shape.
    pub settings: ActionSettings,
    /// What the object is called, or the name of the shape.
    pub name: Option<String>,
    /// The object that it goes in, or none for it to be at the top.
    pub parent: Option<Entity>,
    /// Where it is, from its parent if it has one.
    pub transform: Transform,
}

impl Action for AddMesh {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        self.parent
            .map_or(Ok(()), |parent| ctx.object(Some(parent)).map(drop))
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let (_, settings) = described(ctx, &self.kind, &self.settings.0).ok()?;
        let ready = Unready::again(&self.kind, &settings, &Arc::default());
        ready.compute(ctx, settings, None)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let (look, settings) = described(ctx, &self.kind, &self.settings.0)?;
        let label = label_of(&look, &settings);
        let ready = ctx.session.remove::<ReadyOperation>();
        let ready = ready.filter(|ready| {
            ready.is_again(&self.kind, &settings) && *ready.base == EditMesh::default()
        });
        let (base, result) = match ready {
            Some(ready) => (ready.base, ready.result.map_err(ActionError::new)?),
            None => {
                let base = Arc::default();
                let result = apply(ctx.world, &self.kind, &settings, &base, None)?;
                (base, result)
            }
        };
        let name = self.name.unwrap_or_else(|| tr(label).to_owned());
        let path = free_path(ctx.world.resource::<Assets>().as_deref(), &name, &[]);
        let mut object = Spawn::default()
            .with(&Name(name))
            .with(&self.transform)
            .with(&EditableMesh { path: path.clone() });
        if let Some(parent) = self.parent {
            object = object.with(&ChildOf(parent));
        }
        let mesh = ReplaceMesh {
            path: path.clone(),
            mesh: Some(result.clone()),
        };
        let changes = Batch(vec![Box::new(mesh), Box::new(object)]);
        ctx.commands.run(tr(label), changes);
        ctx.answer = counts(&result);
        ctx.session.insert(LastOperation {
            look,
            label,
            settings,
            base,
            result,
            before: None,
            path,
        });
        Ok(())
    }

    fn kinds(ctx: &ActionContext) -> Vec<ActionKind> {
        kinds(ctx, |look| {
            let mut menus = look.entries.iter().filter_map(|entry| entry.menu);
            menus.any(|menu| menu.id == menus::ADD.id)
        })
    }
}

/// Makes a mesh with an operation that starts from nothing. Once the mesh is in the scene and this is in the
/// session, the user can change the settings.
///
/// # Arguments
///
/// * `ctx` - What the action knows.
/// * `kind` - The operation.
/// * `label` - What the user reads for it.
/// * `given` - Its settings. The others are the usual ones.
/// * `path` - Where the mesh will be.
///
/// # Errors
///
/// Fails if there is no such operation, or if it cannot have these settings.
pub fn new_mesh(
    ctx: &ActionContext,
    kind: &str,
    label: &'static str,
    given: &Value,
    path: String,
) -> Result<LastOperation, ActionError> {
    let (look, settings) = described(ctx, kind, given)?;
    let base = Arc::default();
    let result = apply(ctx.world, kind, &settings, &base, None)?;
    Ok(LastOperation {
        look,
        label,
        settings,
        base,
        result,
        before: None,
        path,
    })
}

/// Does the last operation on a mesh again from its start, with other settings, instead of adding to
/// it. Nothing else can have changed the mesh since then.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.change_last")]
pub struct ChangeLast {
    /// The settings of the operation to change. The others stay as they are.
    pub settings: ActionSettings,
}

impl Action for ChangeLast {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.check_stopped()?;
        let last = ctx.session.get::<LastOperation>();
        match last.is_some_and(|last| last.is_current(ctx.world)) {
            true => Ok(()),
            false => Err(ActionError::new(tr("There is no operation to change"))),
        }
    }

    fn prepare(&self, ctx: &ActionContext) -> Option<Task<Prepared>> {
        let last = ctx.session.get::<LastOperation>()?;
        let kind = last.look.id();
        let settings = merged(last.settings.clone(), &self.settings.0);
        let ready = ctx.session.get::<ReadyOperation>();
        if ready.is_some_and(|ready| ready.is_from(&last.base, kind, &settings)) {
            return None;
        }
        let ready = Unready::again(kind, &settings, &last.base);
        ready.compute(ctx, settings, last.before.clone())
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let last = ctx.session.get::<LastOperation>().cloned();
        let last = last.ok_or_else(missing_operation)?;
        let kind = last.look.id();
        let changed = changed(&last.settings, &self.settings.0);
        check(ctx.world, kind, &changed, &last.look)?;
        let settings = merged(last.settings.clone(), &self.settings.0);
        let ready = ctx.session.remove::<ReadyOperation>();
        let ready = ready.filter(|ready| ready.is_from(&last.base, kind, &settings));
        let result = match ready {
            Some(ready) => ready.result.map_err(ActionError::new)?,
            None => {
                let before = last.before.as_deref();
                apply(ctx.world, kind, &settings, &last.base, before)?
            }
        };
        let last = LastOperation {
            settings,
            result,
            ..last
        };
        done(ctx, last);
        Ok(())
    }
}

/// The result of an [`Operate`] that was already computed, in the background or by a panel, for the
/// action not to do it again. It is in the session. The action computes it when it is not there.
#[derive(Resource, Clone)]
#[resource(id = "modeling_editor.ready_operation")]
pub struct ReadyOperation {
    pub action: Operate,
    /// The mesh of the object.
    pub mesh: Arc<EditMesh>,
    /// The one that the operation started from.
    pub base: Arc<EditMesh>,
    /// Or why it cannot be done.
    pub result: Result<Arc<EditMesh>, String>,
}

impl ReadyOperation {
    /// Whether it is what an action would give.
    ///
    /// # Arguments
    ///
    /// * `action` - What to do.
    /// * `mesh` - The mesh now.
    fn is_for(&self, action: &Operate, mesh: &Arc<EditMesh>) -> bool {
        self.action == *action && Arc::ptr_eq(&self.mesh, mesh)
    }

    /// Whether it is this operation, whatever the mesh.
    ///
    /// # Arguments
    ///
    /// * `kind` - The operation.
    /// * `settings` - All of its settings.
    fn is_again(&self, kind: &str, settings: &Value) -> bool {
        self.action.kind == kind && self.action.settings.0 == *settings
    }

    /// Whether it is this operation, from this mesh.
    ///
    /// # Arguments
    ///
    /// * `base` - The mesh to start from.
    /// * `kind` - The operation.
    /// * `settings` - All of its settings.
    fn is_from(&self, base: &Arc<EditMesh>, kind: &str, settings: &Value) -> bool {
        Arc::ptr_eq(&self.base, base) && self.is_again(kind, settings)
    }
}

/// A [`ReadyOperation`] that is not computed yet.
struct Unready {
    action: Operate,
    mesh: Arc<EditMesh>,
    /// `None` for all of the mesh, that takes a while to select.
    base: Option<Arc<EditMesh>>,
}

impl Unready {
    /// An operation that does not start from what is selected on an object.
    ///
    /// # Arguments
    ///
    /// * `kind` - The operation.
    /// * `settings` - All of its settings.
    /// * `base` - The mesh to start from.
    fn again(kind: &str, settings: &Value, base: &Arc<EditMesh>) -> Self {
        let action = Operate {
            kind: kind.to_owned(),
            settings: ActionSettings(settings.clone()),
            ..Operate::default()
        };
        Self {
            action,
            mesh: base.clone(),
            base: Some(base.clone()),
        }
    }

    /// Computes it in the background. `None` if the plugin of the operation is gone.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the operations are.
    /// * `settings` - All of the settings of the operation.
    /// * `before` - The mesh whose selection stays, if any.
    fn compute(
        self,
        ctx: &ActionContext,
        settings: Value,
        before: Option<Arc<EditMesh>>,
    ) -> Option<Task<Prepared>> {
        let kind = find_operation(ctx.world, &self.action.kind)?;
        let compute = move || -> Prepared {
            let whole = || Arc::new(all_selected(&self.mesh));
            let base = self.base.unwrap_or_else(whole);
            let result = apply_operation(&kind, &settings, &base, before.as_deref());
            let ready = ReadyOperation {
                action: self.action,
                mesh: self.mesh,
                base,
                result,
            };
            Box::new(move |session| session.insert(ready))
        };
        Some(ctx.tasks.start(compute))
    }
}

/// Changes the mesh, and remembers how for the user to change the settings.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `last` - What was done.
fn done(ctx: &mut ActionContext, last: LastOperation) {
    let change = ReplaceMesh {
        path: last.path.clone(),
        mesh: Some(last.result.clone()),
    };
    ctx.answer = counts(&last.result);
    ctx.commands.run(tr(last.label), change);
    ctx.session.insert(last);
}

/// How many elements a mesh has, and how many are selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn counts(mesh: &EditMesh) -> Value {
    let selection = Selection::of(mesh);
    let selected = |domain| selection.elements(domain).count();
    json!({
        "vertices": mesh.count(Domain::Vertex),
        "edges": mesh.count(Domain::Edge),
        "faces": mesh.count(Domain::Face),
        "selected": {
            "vertices": selected(Domain::Vertex),
            "edges": selected(Domain::Edge),
            "faces": selected(Domain::Face),
        },
    })
}

/// The mesh that an operation starts from.
///
/// # Arguments
///
/// * `mesh` - The mesh of the object.
/// * `faces` - Those to work on, or none for what is selected.
///
/// # Errors
///
/// Fails if the mesh does not have one of these faces.
pub fn base_of(mesh: &Arc<EditMesh>, faces: Option<&[u32]>) -> Result<Arc<EditMesh>, ActionError> {
    let Some(faces) = faces else {
        return Ok(mesh.clone());
    };
    let mut wanted = vec![false; mesh.count(Domain::Face)];
    for face in faces {
        let face = wanted.get_mut(*face as usize);
        *face.ok_or_else(|| ActionError::new(tr("The mesh does not have this element")))? = true;
    }
    let mut base = EditMesh::clone(mesh);
    Selection::of_faces(mesh, |face| wanted[face as usize]).write(&mut base);
    Ok(Arc::new(base))
}

/// A mesh with nothing hidden and everything selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn all_selected(mesh: &EditMesh) -> EditMesh {
    let mut mesh = mesh.clone();
    for domain in [Domain::Vertex, Domain::Edge, Domain::Face] {
        mesh.remove_values(domain, names::HIDDEN);
    }
    Selection::of_vertices(&mesh, |_| true).write(&mut mesh);
    mesh
}

/// Does an operation.
///
/// # Arguments
///
/// * `world` - Where the operations are.
/// * `kind` - The one to do.
/// * `settings` - All of its settings.
/// * `base` - The mesh to start from.
/// * `before` - The mesh whose selection stays, if any.
fn apply(
    world: WorldView,
    kind: &str,
    settings: &Value,
    base: &EditMesh,
    before: Option<&EditMesh>,
) -> Result<Arc<EditMesh>, ActionError> {
    let kind = find_operation(world, kind).ok_or_else(missing_operation)?;
    apply_operation(&kind, settings, base, before).map_err(ActionError::new)
}

/// How an operation is shown, with all of its settings.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `kind` - The operation.
/// * `given` - The settings that are not the usual ones.
fn described(
    ctx: &ActionContext,
    kind: &str,
    given: &Value,
) -> Result<(OperationLook, Value), ActionError> {
    let descriptor = operation_descriptor(ctx.world, kind).ok_or_else(missing_operation)?;
    let look = operation_look(ctx.extensions, kind);
    let look = look.unwrap_or_else(|| OperationLook::new(descriptor.id));
    let usual = (descriptor.default_value)().map_err(ActionError::new)?;
    Ok((look, merged(usual, given)))
}

/// Refuses settings that an operation cannot have.
///
/// # Arguments
///
/// * `world` - Where the operations are.
/// * `kind` - The operation.
/// * `given` - Its new settings.
/// * `look` - Their limits.
fn check(
    world: WorldView,
    kind: &str,
    given: &Value,
    look: &OperationLook,
) -> Result<(), ActionError> {
    let descriptor = operation_descriptor(world, kind).ok_or_else(missing_operation)?;
    let info = (descriptor.type_info)();
    check_values(world, info, given, &look.settings.fields).map_err(ActionError::new)
}

/// Settings, with some of them replaced. Those that have settings of their own keep the ones that are
/// not given.
///
/// # Arguments
///
/// * `settings` - All of them.
/// * `given` - Those to replace.
fn merged(mut settings: Value, given: &Value) -> Value {
    let (Some(old), Some(given)) = (settings.as_object_mut(), given.as_object()) else {
        return settings;
    };
    for (name, new) in given {
        let before = old.get_mut(name).map(Value::take);
        let is_part = before.as_ref().is_some_and(|before| is_part(before, new));
        let value = match before {
            Some(before) if is_part => merged(before, new),
            _ => new.clone(),
        };
        old.insert(name.clone(), value);
    }
    settings
}

/// Whether a value only has settings that another one has too. This is not so for the variants of a
/// type, which have different names.
///
/// # Arguments
///
/// * `whole` - The other value.
/// * `part` - The value.
fn is_part(whole: &Value, part: &Value) -> bool {
    let both = whole.as_object().zip(part.as_object());
    both.is_some_and(|(whole, part)| part.keys().all(|name| whole.contains_key(name)))
}

/// The settings that are not as before. The others are not checked: a gesture can go past the limits
/// of a field.
///
/// # Arguments
///
/// * `before` - The settings.
/// * `given` - The new ones.
fn changed(before: &Value, given: &Value) -> Value {
    let given = given.as_object().into_iter().flatten();
    let new = given.filter(|(name, value)| before.get(name) != Some(value));
    Value::Object(
        new.map(|(name, value)| (name.clone(), value.clone()))
            .collect(),
    )
}

/// What the user reads for an operation: the line of the menu that has the most of these settings.
///
/// # Arguments
///
/// * `look` - The operation.
/// * `settings` - All of its settings.
fn label_of(look: &OperationLook, settings: &Value) -> &'static str {
    let is_one = |preset: &&[(&str, Value)]| {
        let mut preset = preset.iter();
        preset.all(|(name, value)| settings.get(name) == Some(value))
    };
    let entries = look.entries.iter();
    let fitting = entries.filter(|entry| is_one(&&*entry.preset));
    let best = fitting.rev().max_by_key(|entry| entry.preset.len());
    let entry = best.or(look.entries.first());
    entry.map_or("Change the mesh", |entry| entry.label)
}

/// Every look, by the id of its operation.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
fn looks(extensions: &Extensions) -> HashMap<&'static str, OperationLook> {
    let looks = extensions.get::<OperationLooks>();
    let looks = looks.filter_map(|look| look.call(OperationLook::clone));
    looks.map(|look| (look.id(), look)).collect()
}

/// How to show an operation. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `id` - The id of the operation.
pub fn operation_look(extensions: &Extensions, id: &str) -> Option<OperationLook> {
    let mut looks = extensions.get::<OperationLooks>();
    looks.find_map(|look| look.call(|look| (look.id() == id).then(|| look.clone()))?)
}

/// The settings of an operation. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `world` - Where the operations are.
/// * `kind` - The operation.
pub fn operation_descriptor(world: WorldView, kind: &str) -> Option<ComponentDescriptor> {
    find_operation(world, kind)?.call(|kind| kind.descriptor())
}

/// The operations that an action can do.
///
/// # Arguments
///
/// * `ctx` - Where they are.
/// * `is_wanted` - Whether to have one of them, from its look.
fn kinds(ctx: &ActionContext, is_wanted: fn(&OperationLook) -> bool) -> Vec<ActionKind> {
    let Some(operations) = ctx.world.resource::<Extensions>() else {
        return Vec::new();
    };
    let mut looks = looks(ctx.extensions);
    let kinds = operations.get::<Operations>();
    let kinds = kinds.filter_map(|kind| kind.call(|kind| kind.descriptor()));
    let kinds = kinds.filter_map(|settings| {
        let look = looks.remove(settings.id);
        let look = look.unwrap_or_else(|| OperationLook::new(settings.id));
        is_wanted(&look).then(|| ActionKind {
            label: look.entries.first().map_or("", |entry| entry.label),
            settings,
            look: Some(look.settings),
        })
    });
    kinds.collect()
}

/// Tells that the plugin of an operation is gone.
fn missing_operation() -> ActionError {
    ActionError::new(missing())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OperationEntry;

    #[test]
    fn an_operation_has_the_label_of_its_line() {
        let look = OperationLook::new("test.delete")
            .entry(OperationEntry::hidden("Delete"))
            .entry(OperationEntry::hidden("Delete faces").with("what", "Faces"));
        let label = |what: &str| label_of(&look, &json!({ "what": what }));
        assert_eq!(label("Faces"), "Delete faces");
        assert_eq!(label("Edges"), "Delete");
    }

    #[test]
    fn only_new_settings_are_checked() {
        let before = json!({ "a": 1, "b": 2 });
        let given = json!({ "a": 1, "b": 3 });
        assert_eq!(changed(&before, &given), json!({ "b": 3 }));
        assert_eq!(merged(before, &json!({ "b": 3 })), given);
    }

    #[test]
    fn settings_in_others_are_kept_but_not_those_of_another_kind() {
        let before = json!({ "at": { "center": 1, "turn": 2 }, "kind": { "Line": 1 } });
        let given = json!({ "at": { "turn": 3 }, "kind": { "Curve": 2 } });
        let after = json!({ "at": { "center": 1, "turn": 3 }, "kind": { "Curve": 2 } });
        assert_eq!(merged(before, &given), after);
    }
}
