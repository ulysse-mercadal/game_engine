//! What the user and AIs can do to the objects of the scene.

use crate::edits::{self, Axis};
use asset_editor_types::{name_of, spawn};
use bevy_reflect::Reflect;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::{Icon, tr, tr_with};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, EditorRegistrar, FieldLook,
};
use engine_api::SetComponent;
use engine_api::ecs::{ChildOf, Component, Entity};
use glam::Vec3;
use scene_editor_types::{ancestors, is_any_visible, set_active, set_hidden};
use scene_types::{Name, Transform};

pub const DUPLICATE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::D);
pub const GROUP: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::G);
const NEW: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::N);

/// Adds all of them, in the order of the menu.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let new = ActionEntry::new("New object", AddObject::default());
    let look = ActionLook::new("New object").entry(new.icon(Icon::Add).shortcut(NEW));
    registrar.action(look);
    registrar.action(ActionLook::<AddFile>::new("Add a file"));
    let duplicate = ActionEntry::new("Duplicate", DuplicateObjects::default());
    let duplicate = duplicate.icon(Icon::Duplicate).shortcut(DUPLICATE);
    registrar.action(ActionLook::new("Duplicate").entry(duplicate));
    let group = ActionEntry::new("Make a group", MakeGroup::default());
    let group = group.icon(Icon::Group).shortcut(GROUP);
    registrar.action(ActionLook::new("Make a group").entry(group));
    let mut align = ActionLook::new("Align").field(FieldLook::new("axis", "Axis"));
    for axis in Axis::ALL {
        let objects = Vec::new();
        align = align.entry(ActionEntry::new(axis.label(), Align { objects, axis }));
    }
    registrar.action(align);
    let hide = ActionEntry::new("Hide or show", ShowObjects::default());
    let hide = hide.icon(Icon::Hidden);
    let hide = hide.shortcut(KeyboardShortcut::new(Modifiers::NONE, Key::H));
    registrar.action(ActionLook::new("Hide or show").entry(hide));
    let delete = ActionEntry::new("Delete", DeleteObjects::default()).icon(Icon::Delete);
    let delete = delete.shortcut(KeyboardShortcut::new(Modifiers::NONE, Key::Delete));
    registrar.action(ActionLook::new("Delete").entry(delete));
    registrar.action(ActionLook::<ActivateObjects>::new("Enable or disable"));
    registrar.action(ActionLook::<MoveObjects>::new("Move in the hierarchy"));
    registrar.action(ActionLook::<RenameObject>::new("Rename"));
    registrar.action(ActionLook::<SelectObjects>::new("Select"));
}

/// Creates a new empty object in the scene, and selects it. It only has a name and a place.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.add_entity")]
pub struct AddObject {
    /// How to call it, or a usual name.
    pub name: Option<String>,
    /// The object to put it below, or none.
    pub parent: Option<Entity>,
}

impl Action for AddObject {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        match self.parent {
            Some(parent) => ctx.object(Some(parent)).map(drop),
            None => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let name = self.name.unwrap_or_else(|| tr("Object").to_owned());
        edits::add_entity(ctx.commands, name, self.parent);
        Ok(())
    }
}

/// Adds a file of the project to the scene, such as a 3D model or an image, as a new object that is
/// selected.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.add_file")]
pub struct AddFile {
    /// Its path, from the folder of the assets.
    pub path: String,
    /// The object to put it below, or none.
    pub parent: Option<Entity>,
    /// Where to put it, from its parent if it has one.
    pub translation: Vec3,
}

impl Action for AddFile {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        if self.parent.is_some() {
            ctx.object(self.parent)?;
        }
        match spawn(ctx.extensions, ctx.world, &self.path) {
            Some(_) => Ok(()),
            None => Err(ActionError::new(tr("This file cannot be an object"))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let object = spawn(ctx.extensions, ctx.world, &self.path);
        let object = object.ok_or_else(|| ActionError::new(tr("This file cannot be an object")))?;
        let place = Transform {
            translation: self.translation,
            ..Transform::default()
        };
        let mut object = object.with(&place);
        if let Some(parent) = self.parent {
            object = object.with(&ChildOf(parent));
        }
        let label = tr_with("Add {name}", &[("name", &name_of(&self.path))]);
        ctx.commands.run(label, object);
        Ok(())
    }
}

/// Copies objects with everything below them, at the same place, and selects the copies.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.duplicate")]
pub struct DuplicateObjects {
    /// Those to copy, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for DuplicateObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        edits::duplicate(ctx.commands, &ctx.objects(&self.objects)?);
        Ok(())
    }
}

/// Puts objects below a new one, in the middle of them. They stay where they are in the world.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.group")]
pub struct MakeGroup {
    /// Those to gather, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for MakeGroup {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        edits::group(ctx.world, ctx.commands, &ctx.objects(&self.objects)?);
        Ok(())
    }
}

/// Moves objects along one axis of the world, until they are level with the last one.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.align")]
pub struct Align {
    /// At least two, or the selected ones if there is none. The last one does not move.
    pub objects: Vec<Entity>,
    /// The coordinate that becomes the same for all of them.
    pub axis: Axis,
}

impl Action for Align {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        match ctx.objects(&self.objects)?.len() {
            1 => Err(ActionError::new(tr("Select at least two objects"))),
            _ => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        edits::align(ctx.world, ctx.commands, &objects, self.axis);
        Ok(())
    }
}

/// Hides objects in the view with everything below them, or shows them again. They still work in
/// the game.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.hide")]
pub struct ShowObjects {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// Whether they are seen. Without it, hides them if at least one is seen, and shows them all
    /// otherwise.
    pub is_visible: Option<bool>,
}

impl Action for ShowObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        let was_visible = is_any_visible(ctx.world, &objects);
        let hides = !self.is_visible.unwrap_or(!was_visible);
        set_hidden(ctx.world, ctx.commands, &objects, hides);
        Ok(())
    }
}

/// Removes objects from the scene, with everything below them.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.delete")]
pub struct DeleteObjects {
    /// Those to remove, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for DeleteObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        edits::delete(ctx.commands, &ctx.objects(&self.objects)?);
        Ok(())
    }
}

/// Turns objects on or off for the whole game, with everything below them. One that is off is not
/// drawn, and no system sees it.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "scene.activate")]
pub struct ActivateObjects {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// Whether they are on.
    pub is_active: bool,
}

impl Default for ActivateObjects {
    fn default() -> Self {
        Self {
            objects: Vec::new(),
            is_active: true,
        }
    }
}

impl Action for ActivateObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        set_active(ctx.world, ctx.commands, &objects, self.is_active);
        Ok(())
    }
}

/// Puts objects below another one in the hierarchy, or at the root. They stay where they are in
/// the world, and follow their new parent from then on.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.set_parent")]
pub struct MoveObjects {
    /// Those to put elsewhere, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// The object to put them below, or none for the root.
    pub parent: Option<Entity>,
}

impl Action for MoveObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        let Some(parent) = self.parent else {
            return Ok(());
        };
        let parent = ctx.object(Some(parent))?;
        let is_moved = |it: &Entity| objects.contains(it);
        if is_moved(&parent) || ancestors(ctx.world, parent).any(|it| is_moved(&it)) {
            return Err(ActionError::new(tr("An object cannot go below itself")));
        }
        Ok(())
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = ctx.objects(&self.objects)?;
        edits::move_to(ctx.world, ctx.commands, &objects, self.parent);
        Ok(())
    }
}

/// Gives another name to an object.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.rename")]
pub struct RenameObject {
    /// The one to rename, or the last selected one.
    pub object: Option<Entity>,
    /// Its new name, which cannot be empty.
    pub name: String,
}

impl Action for RenameObject {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.object(self.object).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let object = ctx.object(self.object)?;
        if self.name.trim().is_empty() {
            return Err(ActionError::new(tr("The name is empty")));
        }
        let command = SetComponent::new(object, &Name(self.name));
        ctx.commands.run(tr("Rename"), command);
        Ok(())
    }
}

/// Selects objects, for the actions that come next and for the user to see them. This is not
/// undone.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.select")]
pub struct SelectObjects {
    /// Those to select, the main one last. None to select nothing.
    pub objects: Vec<Entity>,
}

impl Action for SelectObjects {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        match &*self.objects {
            [] => Ok(()),
            objects => ctx.objects(objects).map(drop),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        ctx.selection.select_all(self.objects);
        Ok(())
    }
}
