use crate::COMPONENT;
use crate::bound::BoundHook;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{ChildOf, Component, Entity, Value, value_of};
use engine_api::{CommandError, Spawn};
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_editor_types::{
    InSteps, MenuAction, MenuActions, MeshToChange, NewModifier, OperationMenu, Steps, WorkOn,
    apply_operation, find_operation, menus, missing,
};
use scene_types::{Name, Transform};
use serde_json::json;
use std::sync::Arc;

const HOOKS: OperationMenu = OperationMenu::new("modeling.hooks", "Hooks", 32)
    .opened_with(&[KeyboardShortcut::new(Modifiers::CTRL, Key::H)])
    .inside(&menus::VERTEX_MORE);

const TO_NEW: &str = "Hook to a new object";
const TO_SELECTED: &str = "Hook to the other selected object";

/// The operation that puts what is selected in a group.
const ASSIGN: &str = "mesh.assign_group";

/// Adds the action, with its lines in the menus.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<AddHook>::new(TO_NEW));
    let to_selected = AddHook {
        uses_selected: true,
        ..AddHook::default()
    };
    let lines = [(TO_NEW, AddHook::default()), (TO_SELECTED, to_selected)];
    for (label, action) in lines {
        let line = MenuAction::new(label, &HOOKS, action).only_on(WorkOn::Mesh);
        registrar.provide::<MenuActions>(Box::new(line));
    }
}

/// Makes the selected vertices of a mesh follow another object from now on: moving, turning or scaling
/// this object pulls them. It adds a group with these vertices and a modifier `modifier.hook`.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "hook.add")]
pub struct AddHook {
    /// What has the mesh, or the last selected object.
    pub object: Option<Entity>,
    /// The object that pulls the vertices. Without one, it is a new object in the middle of them.
    pub hook: Option<Entity>,
    /// Takes the other selected object when no hook is given, instead of a new one.
    pub uses_selected: bool,
}

/// What the vertices follow.
enum Follows {
    /// An object that is there.
    Other(Entity),
    /// A new one, at this place in the mesh.
    New(Vec3),
}

impl Action for AddHook {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let target = MeshToChange::of(ctx, self.object)?;
        middle(&target.mesh)?;
        self.other(ctx, target.object).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let target = MeshToChange::of(ctx, self.object)?;
        let object = target.object;
        let middle = middle(&target.mesh)?;
        let other = self.other(ctx, object)?;
        let name = other.and_then(|other| Some(ctx.world.get::<Name>(other)?.0.clone()));
        let hook = tr("Hook");
        let name = name.map_or_else(|| hook.to_owned(), |name| format!("{hook} {name}"));
        let label = match other {
            Some(_) => TO_SELECTED,
            None => TO_NEW,
        };
        let group = free_name(target.mesh.weights().groups(), &name);
        let hooked = Hooked {
            name,
            mesh: with_group(ctx, &target.mesh, &group)?,
            group,
            follows: other.map_or(Follows::New(middle), Follows::Other),
        };
        let change = InSteps {
            objects: vec![object],
            change: move |steps: &mut Steps| hooked.hook(steps, object),
        };
        ctx.commands.run(tr(label), change);
        Ok(())
    }
}

impl AddHook {
    /// The object that is there already and that pulls the vertices, if there has to be one.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the action knows.
    /// * `object` - What has the mesh.
    fn other(&self, ctx: &ActionContext, object: Entity) -> Result<Option<Entity>, ActionError> {
        let other = match (self.hook, self.uses_selected) {
            (Some(hook), _) => ctx.object(Some(hook))?,
            (None, false) => return Ok(None),
            (None, true) => {
                let selected = ctx.objects(&[])?;
                let other = selected.into_iter().rev().find(|other| *other != object);
                other.ok_or_else(|| ActionError::new(tr("Select another object too")))?
            }
        };
        match other == object {
            true => Err(ActionError::new(tr("A mesh cannot be hooked to itself"))),
            false => Ok(Some(other)),
        }
    }
}

/// The middle of the selected vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// Fails if nothing is selected.
fn middle(mesh: &EditMesh) -> Result<Vec3, ActionError> {
    let selection = Selection::of(mesh);
    let selected = selection.elements(Domain::Vertex);
    let places: Vec<_> = selected.map(|vertex| mesh.position(vertex)).collect();
    match places.is_empty() {
        true => Err(ActionError::new(tr("Select vertices first"))),
        false => Ok(places.iter().sum::<Vec3>() / places.len() as f32),
    }
}

/// The mesh with its selected vertices in a new group.
///
/// # Arguments
///
/// * `ctx` - What the action knows.
/// * `mesh` - The mesh.
/// * `group` - The name of the group.
///
/// # Errors
///
/// Fails if the plugin that makes groups is gone.
fn with_group(
    ctx: &ActionContext,
    mesh: &EditMesh,
    group: &str,
) -> Result<Arc<EditMesh>, ActionError> {
    let assign = find_operation(ctx.world, ASSIGN);
    let gone = || ActionError::new(missing());
    let settings = json!({ "name": group, "weight": 1.0 });
    apply_operation(&assign.ok_or_else(gone)?, &settings, mesh, None).map_err(ActionError::new)
}

/// A name with a number after it if there is one like it already.
///
/// # Arguments
///
/// * `taken` - Those that are there.
/// * `name` - The name.
fn free_name(taken: &[String], name: &str) -> String {
    let numbered = (2..).map(|number| format!("{name} {number}"));
    let mut names = std::iter::once(name.to_owned()).chain(numbered);
    let free = names.find(|name| !taken.contains(name));
    free.unwrap_or_default()
}

/// A mesh with a new group, and what this group follows.
struct Hooked {
    mesh: Arc<EditMesh>,
    /// The name of the modifier, and of the new object if there is one.
    name: String,
    group: String,
    follows: Follows,
}

impl Hooked {
    /// Changes the scene.
    ///
    /// # Arguments
    ///
    /// * `steps` - What makes the changes.
    /// * `object` - What has the mesh.
    fn hook(self, steps: &mut Steps, object: Entity) -> Result<(), CommandError> {
        let stored = steps.own_mesh(object)?;
        steps.replace(&stored.path, EditMesh::clone(&self.mesh))?;
        let place = steps.place(object);
        let hook = match self.follows {
            Follows::Other(hook) => hook,
            Follows::New(middle) => add_object(steps, object, &self.name, middle)?,
        };
        let rest = place.inverse() * steps.place(hook);
        if !rest.is_finite() {
            return Err(CommandError::new("the object is flat"));
        }
        let bound = BoundHook {
            object: Some(hook),
            rest: Some(rest),
        };
        let mut settings = value_of(&bound).map_err(CommandError::new)?;
        if let Some(settings) = settings.as_object_mut() {
            settings.insert("group".to_owned(), Value::String(self.group));
        }
        let modifier = NewModifier {
            name: self.name,
            component: COMPONENT,
            settings,
        };
        steps.add_modifier(object, modifier, true).map(drop)
    }
}

/// Adds an object that pulls vertices, next to the one that has the mesh.
///
/// # Arguments
///
/// * `steps` - What makes the changes.
/// * `object` - What has the mesh.
/// * `name` - The one of the new object.
/// * `middle` - Where it is, in the mesh.
fn add_object(
    steps: &mut Steps,
    object: Entity,
    name: &str,
    middle: Vec3,
) -> Result<Entity, CommandError> {
    let middle = steps.place(object).transform_point3(middle);
    let place = Transform::from_affine(&Affine3A::from_translation(middle));
    let place = place.ok_or_else(|| CommandError::new("the object would be too far"))?;
    let hook = Spawn::default().with(&Name(name.to_owned())).with(&place);
    let hook = steps.add(hook)?;
    let parent = steps.world.get::<ChildOf>(object).map(|parent| parent.0);
    steps.move_below(hook, parent)?;
    Ok(hook)
}
