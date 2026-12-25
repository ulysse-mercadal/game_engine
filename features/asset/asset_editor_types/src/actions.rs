//! What the user and AIs can do with the files of the project.

use crate::{can_open, name_of, open, spawn};
use bevy_reflect::Reflect;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{Action, ActionContext, ActionError};
use engine_api::ecs::{ChildOf, Component, Entity};
use glam::Vec3;
use scene_types::Transform;

/// Adds a file of the project to the scene, such as a 3D model or an image, as a new object that is
/// selected.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "asset.add")]
pub struct AddAsset {
    /// Its path, from the folder of the assets.
    pub path: String,
    /// The object to put it below, or none.
    pub parent: Option<Entity>,
    /// Where to put it, from its parent if it has one.
    pub translation: Vec3,
}

impl Action for AddAsset {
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

/// Opens a file of the project in the editor, such as a scene. What is not saved in the current
/// scene is asked about first.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "asset.open")]
pub struct OpenAsset {
    /// Its path, from the folder of the assets.
    pub path: String,
}

impl Action for OpenAsset {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        match can_open(ctx.extensions, ctx.world, &self.path) {
            true => Ok(()),
            false => Err(ActionError::new(tr("This file cannot be opened"))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        open(ctx.extensions, ctx.world, &self.path, ctx.commands);
        Ok(())
    }
}
