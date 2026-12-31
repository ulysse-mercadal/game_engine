//! What the user and AIs can do to the animation of the scene.

use crate::keying::Wanted;
use crate::session::Session;
use crate::{WORKSPACE, canvas, curve_actions, key_actions, keying};
use bevy_reflect::Reflect;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::{Icon, tr};
use editor_api::{Action, ActionContext, ActionEntry, ActionError, ActionLook, EditorRegistrar};
use engine_api::ecs::{Component, Entity};
use serde_json::json;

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
    key_actions::register(registrar);
    curve_actions::register(registrar);
}

/// Adds keys with the values that objects have now: their position, their rotation and their scale,
/// or the properties that are given. The answer has those that were `skipped`, since their object does
/// not have them. To write other values, use `animation.set_keys`.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.insert")]
pub struct InsertKeys {
    /// Those to animate, or the selected ones if there is none.
    pub objects: Vec<Entity>,
    /// What to key instead, on any object. Then `objects` does nothing.
    pub properties: Vec<Wanted>,
    /// When, counted in frames, or the current one.
    pub frame: Option<f32>,
}

impl Action for InsertKeys {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        if self.properties.is_empty() {
            return ctx.objects(&self.objects).map(drop);
        }
        let mut checked = self.properties.iter().map(|wanted| wanted.check(ctx.world));
        let first = checked.next().unwrap_or(Ok(()));
        match checked.any(|other| other.is_ok()) {
            true => Ok(()),
            false => first,
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let wanted = match self.properties.is_empty() {
            true => canvas::placement(&ctx.objects(&self.objects)?),
            false => self.properties,
        };
        let skipped = wanted.iter().filter(|it| it.check(ctx.world).is_err());
        let skipped: Vec<_> = skipped
            .map(|it| json!([it.object, it.component, it.property]))
            .collect();
        if !skipped.is_empty() {
            ctx.answer = json!({ "skipped": skipped });
        }
        let shown = ctx.session.get_or_default::<Session>().key_frame();
        let edit = keying::insert(ctx.world, self.frame.unwrap_or(shown), &wanted);
        edit.run(ctx, tr("Insert keys"));
        Ok(())
    }
}

/// Plays the animation of the scene in the view, stops it, or shows one of its frames. The scene
/// does not change. Opens the workspace of the animation, except to stop it.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.play")]
pub struct PlayAnimation {
    /// Whether it plays. Without it, starts what is stopped and stops what plays.
    pub is_playing: Option<bool>,
    /// Shows this frame. The animation only plays from there if `is_playing` says so.
    pub frame: Option<f32>,
}

impl Action for PlayAnimation {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let session = ctx.session.get_or_default::<Session>();
        let is_left = ctx.workspace.id != WORKSPACE;
        if is_left && !session.is_play_asked {
            session.stop();
        }
        let is_playing = self.is_playing.unwrap_or(match self.frame {
            Some(_) => false,
            None => !session.is_playing,
        });
        if let Some(frame) = self.frame {
            session.go_to(frame);
        }
        if is_playing != session.is_playing {
            session.toggle_play();
        }
        session.is_play_asked = is_playing;
        let is_shown = is_playing || self.frame.is_some();
        if is_shown && is_left {
            ctx.commands.open_workspace(WORKSPACE);
        }
        Ok(())
    }
}
