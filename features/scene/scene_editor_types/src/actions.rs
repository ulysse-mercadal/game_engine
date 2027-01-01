//! What the user and AIs can do to the objects of the scene.

use crate::edits::{self, Axis};
use crate::{ancestors, is_any_visible, set_active, set_hidden};
use bevy_reflect::Reflect;
use editor_api::ui_kit::tr;
use editor_api::{Action, ActionContext, ActionError};
use engine_api::ecs::{Component, Entity};
use engine_api::{Batch, Command, RemoveComponent, SetComponent};
use scene_types::{Layer, Name};
use std::collections::HashSet;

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
    /// Whether they also leave each other. Without it, those below another one of them stay below it.
    pub takes_apart: bool,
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
        let objects = match self.takes_apart {
            true => objects,
            false => edits::without_children(ctx.world, &objects),
        };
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

/// Changes which layer objects are in, which decides what cameras and lights reach them.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "scene.set_layer")]
pub struct ChangeLayer {
    /// Those to change, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// The name of the layer, which can be a new one, or none to be in the one of the parent.
    pub layer: Option<String>,
}

impl Action for ChangeLayer {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let mut objects = ctx.objects(&self.objects)?;
        let layer = self.layer.map(|layer| Layer(layer.trim().to_owned()));
        if layer.is_none() {
            let mut seen = HashSet::new();
            let has_layer = |it: Entity| ctx.world.is_enabled(it, Layer::ID).is_some();
            objects.retain(|it| has_layer(*it) && seen.insert(*it));
        }
        if objects.is_empty() {
            return Ok(());
        }
        let changes = objects.into_iter().map(|object| -> Box<dyn Command> {
            match &layer {
                Some(layer) => Box::new(SetComponent::new(object, layer)),
                None => Box::new(RemoveComponent::new::<Layer>(object)),
            }
        });
        let changes = Batch(changes.collect());
        ctx.commands.run(tr("Change the layer"), changes);
        Ok(())
    }
}
