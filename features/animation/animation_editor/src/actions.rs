//! What the user and AIs can do to the animation of the scene.

use crate::session::Session;
use crate::{WORKSPACE, canvas, keying};
use bevy_reflect::Reflect;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::{Icon, tr};
use editor_api::{Action, ActionContext, ActionEntry, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{Component, Entity};

/// Adds all of them, in the order of the menu.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let insert = ActionEntry::new("Insert keys", InsertKeys::default()).icon(Icon::Keyframe);
    let insert = insert.shortcut(KeyboardShortcut::new(Modifiers::NONE, Key::I));
    registrar.action(ActionLook::new("Insert keys").entry(insert));
    let play = ActionEntry::new("Play the animation", PlayAnimation::default());
    let play = play.icon(Icon::Play).only_in(WORKSPACE);
    let play = play.shortcut(KeyboardShortcut::new(Modifiers::NONE, Key::Space));
    registrar.action(ActionLook::new("Play the animation").entry(play));
}

/// Adds keys to the animation of objects, for where they are at a frame: their position, their
/// rotation and their scale.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.insert")]
pub struct InsertKeys {
    /// Those to animate, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// When, counted in frames, or the current one.
    pub frame: Option<f32>,
}

impl Action for InsertKeys {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        ctx.objects(&self.objects).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let wanted = canvas::placement(&ctx.objects(&self.objects)?);
        let mut session = ctx.session.remove::<Session>().unwrap_or_default();
        let frame = self.frame.unwrap_or(session.frame);
        let edit = keying::insert(ctx.world, frame, &wanted);
        edit.run(ctx.world, ctx.commands, &mut session, tr("Insert keys"));
        ctx.session.insert(session);
        Ok(())
    }
}

/// Plays the animation of the scene in the view, or stops it. The scene does not change.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.play")]
pub struct PlayAnimation {
    /// Whether it plays. Without it, starts what is stopped and stops what plays.
    pub is_playing: Option<bool>,
}

impl Action for PlayAnimation {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let session = ctx.session.get_or_default::<Session>();
        if self.is_playing != Some(session.is_playing) {
            session.toggle_play();
        }
        Ok(())
    }
}
