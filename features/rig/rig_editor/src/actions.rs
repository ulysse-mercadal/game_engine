//! What the user and AIs can do with bones.

use crate::tool;
use bevy_reflect::Reflect;
use edit_mesh_types::EditableMesh;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::{Icon, tr};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, EditorRegistrar, WorldView,
};
use engine_api::ecs::{Component, Entity};
use engine_api::{Batch, Command};
use glam::Vec3;
use rig_types::{AttachToBones, DetachFromBones, KeepPose, RemoveBone};
use scene_editor_types::ToolSettings;
use scene_types::MeshInstance;
use skeleton_types::{Bone, Skin};

/// Adds all of them, in the order of the menu.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let place = ActionEntry::new("Add a bone", PlaceBone::default()).icon(Icon::Bone);
    let place = place.shortcut(KeyboardShortcut::new(Modifiers::SHIFT, Key::B));
    registrar.action(ActionLook::new("Place a bone with the mouse").entry(place));
    registrar.action(ActionLook::<AddBone>::new("Add a bone"));
    let remove = ActionEntry::new("Remove only this bone", RemoveOneBone::default());
    registrar.action(ActionLook::new("Remove only this bone").entry(remove));
    let attach = ActionEntry::new("Attach to the bones", Attach::default()).icon(Icon::Link);
    let attach = attach.shortcut(KeyboardShortcut::new(Modifiers::COMMAND, Key::P));
    registrar.action(ActionLook::new("Attach to the bones").entry(attach));
    let keep = ActionEntry::new("Attach again in this pose", AttachAgain::default());
    registrar.action(ActionLook::new("Attach again in this pose").entry(keep));
    let detach = ActionEntry::new("Detach from the bones", Detach::default());
    registrar.action(ActionLook::new("Detach from the bones").entry(detach));
}

/// Lets the user click where to put a bone, after the selected one. Nothing is added until then:
/// `rig.add_bone` adds one at a known place.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "rig.place_bone")]
pub struct PlaceBone {}

impl Action for PlaceBone {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        match ctx.workspace.uses(None) {
            true => Ok(()),
            false => Err(ActionError::new(tr("This workspace has no tool for bones"))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let settings = ctx.session.get_or_default::<ToolSettings>();
        settings.tool = tool::ID.to_owned();
        tool::start(ctx.world, ctx.selection, ctx.session);
        Ok(())
    }
}

/// Adds a bone at the end of another one, or the first one of a new skeleton, and selects it. A
/// limb is a chain of them, each one with the last as its parent.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "rig.add_bone")]
pub struct AddBone {
    /// The bone that it goes on from, or none to start a skeleton.
    pub parent: Option<Entity>,
    /// Where it starts, in the world. This is where the one before ends.
    pub place: Vec3,
    /// How to call it, or a usual name. A number follows if another bone has it.
    pub name: Option<String>,
}

impl Action for AddBone {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        match self.parent {
            Some(parent) => bone(ctx, Some(parent)).map(drop),
            None => Ok(()),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let add = rig_types::AddBone {
            parent: self.parent,
            place: self.place,
            name: self.name.unwrap_or_else(|| tr("Bone").to_owned()),
            skeleton: tr("Skeleton").to_owned(),
        };
        ctx.commands.run(tr("Add a bone"), add);
        Ok(())
    }
}

/// Removes a bone but not those after it, which go on from the one before. The meshes that
/// followed it now follow that one.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "rig.remove_bone")]
pub struct RemoveOneBone {
    /// The one to remove, or the last selected one.
    pub bone: Option<Entity>,
}

impl Action for RemoveOneBone {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        bone(ctx, self.bone).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let bone = bone(ctx, self.bone)?;
        ctx.commands
            .run(tr("Remove only this bone"), RemoveBone(bone));
        Ok(())
    }
}

/// Attaches the meshes of objects to a skeleton, so that its bones bend them. Each vertex gets
/// weights for the bones around it. A mesh that was detached keeps those that it has, unless the
/// skeleton has new bones: attach it once more to compute them again. The mesh of a file becomes one
/// that can be edited.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "rig.attach")]
pub struct Attach {
    /// Those with a mesh, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// Any bone of the skeleton, or the last selected one.
    pub bone: Option<Entity>,
}

impl Action for Attach {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        bone(ctx, self.bone)?;
        self.meshes(ctx).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let bone = bone(ctx, self.bone)?;
        let attach = |object| AttachToBones { object, bone };
        change_all(ctx, "Attach to the bones", self.meshes(ctx)?, attach);
        Ok(())
    }
}

impl Attach {
    /// The objects to attach.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What has the selection.
    fn meshes(&self, ctx: &ActionContext) -> Result<Vec<Entity>, ActionError> {
        let why = tr("Select an object that has a mesh");
        objects(ctx, &self.objects, has_mesh, why)
    }
}

/// Takes the place of the bones now as the one where the meshes attached to them are not bent.
/// The weights stay.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "rig.keep_pose")]
pub struct AttachAgain {
    /// Those attached to bones, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for AttachAgain {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        attached(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = attached(ctx, &self.objects)?;
        change_all(ctx, "Attach again in this pose", objects, KeepPose);
        Ok(())
    }
}

/// Lets the meshes of objects be as they were made: bones do not bend them anymore. Their weights
/// stay for the next time.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "rig.detach")]
pub struct Detach {
    /// Those attached to bones, or the selected ones if there is none.
    pub objects: Vec<Entity>,
}

impl Action for Detach {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        attached(ctx, &self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let objects = attached(ctx, &self.objects)?;
        change_all(ctx, "Detach from the bones", objects, DetachFromBones);
        Ok(())
    }
}

/// Makes the same change to several objects, that the user undoes as one.
///
/// # Arguments
///
/// * `ctx` - What runs it.
/// * `label` - What the user reads in the menu.
/// * `objects` - Those to change.
/// * `change` - What to do with each one.
fn change_all<C: Command + 'static>(
    ctx: &mut ActionContext,
    label: &'static str,
    objects: Vec<Entity>,
    change: impl Fn(Entity) -> C,
) {
    let changes = objects.into_iter().map(change);
    ctx.commands.run(tr(label), Batch::of(changes));
}

/// The bone that an action is for: the given one, or the last that was selected. One that has a
/// mesh comes after the others: the user more likely wants to attach it.
///
/// # Arguments
///
/// * `ctx` - What has the selection.
/// * `given` - The one of the settings.
fn bone(ctx: &ActionContext, given: Option<Entity>) -> Result<Entity, ActionError> {
    let selected = match given {
        Some(given) => ctx.objects(&[given])?,
        None => ctx.selection.entities().to_vec(),
    };
    let is_bone = |entity: &Entity| ctx.world.get::<Bone>(*entity).is_some();
    let mut bones = selected.into_iter().rev().filter(is_bone);
    let mut without_mesh = bones.clone().filter(|bone| !has_mesh(ctx.world, *bone));
    let found = without_mesh.next().or_else(|| bones.next());
    found.ok_or_else(|| ActionError::new(tr("Select a bone")))
}

/// The attached objects that an action is for.
///
/// # Arguments
///
/// * `ctx` - What has the selection.
/// * `given` - Those of the settings.
fn attached(ctx: &ActionContext, given: &[Entity]) -> Result<Vec<Entity>, ActionError> {
    let why = tr("Select an object attached to bones");
    objects(ctx, given, is_attached, why)
}

/// The objects whose mesh an action changes: the given ones, which must all fit, or those that fit
/// among the selected ones.
///
/// # Arguments
///
/// * `ctx` - What has the selection.
/// * `given` - Those of the settings.
/// * `is_wanted` - Which ones fit.
/// * `why` - What the user reads if there is none.
fn objects(
    ctx: &ActionContext,
    given: &[Entity],
    is_wanted: fn(WorldView, Entity) -> bool,
    why: &str,
) -> Result<Vec<Entity>, ActionError> {
    ctx.check_stopped()?;
    let mut objects = ctx.objects(given)?;
    objects.retain(|entity| is_wanted(ctx.world, *entity));
    match objects.is_empty() || objects.len() < given.len() {
        true => Err(ActionError::new(why)),
        false => Ok(objects),
    }
}

/// Whether an object can be attached.
///
/// # Arguments
///
/// * `world` - Where it is.
/// * `object` - The one to look at.
fn has_mesh(world: WorldView, object: Entity) -> bool {
    world.get::<EditableMesh>(object).is_some() || world.get::<MeshInstance>(object).is_some()
}

/// Whether bones bend an object.
///
/// # Arguments
///
/// * `world` - Where it is.
/// * `object` - The one to look at.
fn is_attached(world: WorldView, object: Entity) -> bool {
    world.get::<Skin>(object).is_some()
}
