//! The moment that is shown, and the frames that the animation lasts.

use crate::session::Session;
use animation_types::{Playhead, ShowFrame, Timeline};
use editor_api::egui::{Context, Ui};
use editor_api::ui_kit::tr;
use editor_api::{GameState, PanelContext, WorldView};
use engine_api::ecs::{Entity, World};
use engine_api::{Command, CommandError, SetComponent, Spawn};
use scene_types::Name;

/// The longest time that a frame of the editor counts for, in seconds.
const LONGEST: f32 = 0.1;

/// The entity that has the timeline of the scene, and this timeline. Without any, it is
/// the usual one.
///
/// # Arguments
///
/// * `world` - The scene.
pub fn of(world: WorldView) -> (Option<Entity>, Timeline) {
    let timelines = world.query::<(Entity, &Timeline)>();
    let found = timelines.iter().next().map(|(it, value)| (it, *value));
    match found {
        Some((entity, timeline)) => (Some(entity), timeline),
        None => (None, Timeline::default()),
    }
}

/// Changes the one of the scene, which may not have any yet.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `timeline` - The new one.
pub fn change(world: WorldView, timeline: &Timeline) -> impl Command + use<> {
    let change: Box<dyn Command> = match of(world).0 {
        Some(entity) => Box::new(SetComponent::new(entity, timeline)),
        None => {
            let name = Name(tr("Animation").to_owned());
            Box::new(Spawn::default().with(&name).with(timeline))
        }
    };
    Quiet(change)
}

/// A change that does not select what it changes: the animated objects stay selected.
struct Quiet(Box<dyn Command>);

impl Command for Quiet {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        Ok(Box::new(Self(self.0.apply(world)?)))
    }
}

/// Makes time go by, and shows the current frame in the scene. Every panel calls it, and the
/// first one of each frame does the work. Returns whether it is this one.
///
/// A game has its own time, and nobody looks at the animation while no panel is drawn:
/// both stop it, except what an action just started.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
pub fn update(ui: &Ui, ctx: &mut PanelContext, session: &mut Session) -> bool {
    let pass = ui.ctx().cumulative_pass_nr();
    let last = std::mem::replace(&mut session.pass, pass);
    if last == pass {
        return false;
    }
    let is_play_asked = std::mem::take(&mut session.is_play_asked);
    let was_hidden = last + 1 != pass && !is_play_asked;
    if ctx.game != GameState::Stopped || was_hidden {
        session.stop();
    }
    if ctx.game != GameState::Stopped {
        return true;
    }
    if session.is_playing {
        let delta = ui.input(|input| input.stable_dt).min(LONGEST);
        session.frame = advance(&of(ctx.world).1, session.frame, delta);
        ui.request_repaint();
    }
    let shown = ctx.world.resource::<Playhead>().and_then(|it| it.0);
    if shown != Some(session.frame) {
        ctx.commands.preview(ShowFrame(Some(session.frame)));
    }
    true
}

/// Stops the animation once no panel shows it, except what an action just started. Called after the
/// panels are drawn.
///
/// # Arguments
///
/// * `window` - The window.
/// * `ctx` - What a panel can read and change.
pub fn stop_unseen(window: &Context, ctx: &mut PanelContext) {
    let session = ctx.session.get_or_default::<Session>();
    let is_seen = session.pass == window.cumulative_pass_nr();
    if !is_seen && !session.is_play_asked {
        session.stop();
    }
}

/// The frame to show some seconds later. It starts again after the last one.
///
/// # Arguments
///
/// * `timeline` - The length and the speed of the animation.
/// * `frame` - The frame before.
/// * `seconds` - The time that went by.
fn advance(timeline: &Timeline, frame: f32, seconds: f32) -> f32 {
    let start = timeline.start as f32;
    let since_start = frame - start + seconds * timeline.frames_per_second;
    start + since_start.rem_euclid(timeline.length())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After the end, it comes back in the animation.
    #[test]
    fn it_starts_again_after_the_last_frame() {
        let timeline = Timeline {
            start: 1,
            end: 10,
            frames_per_second: 10.0,
        };
        assert_eq!(advance(&timeline, 1.0, 0.5), 6.0);
        assert_eq!(advance(&timeline, 10.0, 0.2), 2.0);
        assert_eq!(advance(&timeline, 24.0, 0.1), 5.0);
    }
}
