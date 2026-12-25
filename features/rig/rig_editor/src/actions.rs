//! What the menu of the scene can do with bones.

use crate::tool;
use edit_mesh_types::EditableMesh;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::{Icon, tr};
use editor_api::{Action, ActionContext, WorldView};
use engine_api::ecs::Entity;
use engine_api::{Batch, Command};
use rig_types::{AttachToBones, DetachFromBones, KeepPose, RemoveBone};
use scene_editor_types::ToolSettings;
use scene_types::MeshInstance;
use skeleton_types::{Bone, Skin};

/// Every action of the plugin.
pub fn all() -> [Action; 5] {
    let shortcut = |modifiers, key| Some(KeyboardShortcut::new(modifiers, key));
    [
        Action {
            id: "rig.add_bone",
            label: "Add a bone",
            icon: Some(Icon::Bone),
            shortcut: shortcut(Modifiers::SHIFT, Key::B),
            workspace: None,
            is_enabled: |ctx| ctx.workspace.uses(None),
            run: |ctx| {
                let settings = ctx.session.get_or_default::<ToolSettings>();
                settings.tool = tool::ID.to_owned();
                tool::start(ctx.world, ctx.selection, ctx.session);
            },
        },
        Action {
            id: "rig.remove_bone",
            label: "Remove only this bone",
            icon: None,
            shortcut: None,
            workspace: None,
            is_enabled: |ctx| bone(ctx).is_some(),
            run: |ctx| {
                if let Some(bone) = bone(ctx) {
                    ctx.commands
                        .run(tr("Remove only this bone"), RemoveBone(bone));
                }
            },
        },
        Action {
            id: "rig.attach",
            label: "Attach to the bones",
            icon: Some(Icon::Link),
            shortcut: shortcut(Modifiers::COMMAND, Key::P),
            workspace: None,
            is_enabled: |ctx| bone(ctx).is_some() && !objects(ctx, has_mesh).is_empty(),
            run: |ctx| {
                if let Some(bone) = bone(ctx) {
                    let attach = |object| AttachToBones { object, bone };
                    run(ctx, "Attach to the bones", has_mesh, attach);
                }
            },
        },
        Action {
            id: "rig.keep_pose",
            label: "Attach again in this pose",
            icon: None,
            shortcut: None,
            workspace: None,
            is_enabled: |ctx| !objects(ctx, is_attached).is_empty(),
            run: |ctx| run(ctx, "Attach again in this pose", is_attached, KeepPose),
        },
        Action {
            id: "rig.detach",
            label: "Detach from the bones",
            icon: None,
            shortcut: None,
            workspace: None,
            is_enabled: |ctx| !objects(ctx, is_attached).is_empty(),
            run: |ctx| run(ctx, "Detach from the bones", is_attached, DetachFromBones),
        },
    ]
}

/// Makes the same change to several objects, that the user undoes as one.
///
/// # Arguments
///
/// * `ctx` - what has the selection
/// * `label` - what the user reads in the menu
/// * `is_changed` - which of the selected objects to change
/// * `change` - what to do with each one
fn run<C: Command + 'static>(
    ctx: &mut ActionContext,
    label: &'static str,
    is_changed: fn(WorldView, Entity) -> bool,
    change: impl Fn(Entity) -> C,
) {
    let changes = objects(ctx, is_changed).into_iter().map(change);
    ctx.commands.run(tr(label), Batch::of(changes));
}

/// The last bone that was selected. One that has a mesh comes after the others: the user more
/// likely wants to attach it.
///
/// # Arguments
///
/// * `ctx` - what has the selection
fn bone(ctx: &ActionContext) -> Option<Entity> {
    let selected = ctx.selection.entities().iter().rev().copied();
    let mut bones = selected.filter(|entity| ctx.world.get::<Bone>(*entity).is_some());
    let mut without_mesh = bones.clone().filter(|bone| !has_mesh(ctx.world, *bone));
    without_mesh.next().or_else(|| bones.next())
}

/// Some of the selected objects.
///
/// # Arguments
///
/// * `ctx` - what has the selection
/// * `is_wanted` - which ones
fn objects(ctx: &ActionContext, is_wanted: fn(WorldView, Entity) -> bool) -> Vec<Entity> {
    let selected = ctx.selection.entities().iter().copied();
    selected
        .filter(|entity| is_wanted(ctx.world, *entity))
        .collect()
}

/// Whether an object can be attached.
///
/// # Arguments
///
/// * `world` - where it is
/// * `object` - the one to look at
fn has_mesh(world: WorldView, object: Entity) -> bool {
    world.get::<EditableMesh>(object).is_some() || world.get::<MeshInstance>(object).is_some()
}

/// Whether bones bend an object.
///
/// # Arguments
///
/// * `world` - where it is
/// * `object` - the one to look at
fn is_attached(world: WorldView, object: Entity) -> bool {
    world.get::<Skin>(object).is_some()
}
