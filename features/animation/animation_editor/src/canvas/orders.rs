//! What a key or a menu asks for, such as to copy the selected keys.

use super::Canvas;
use crate::actions::InsertKeys;
use crate::curve_actions::{ChangeCurves, CurveOf};
use crate::edit::{KeyChange, copy, paste};
use crate::key_actions::{ChangeKeys, CurveKeys, DeleteKeys, SetKeys};
use crate::keyboard::Do;
use crate::session::Session;
use crate::shown::Shown;
use crate::timeline;
use crate::transform::Kind;
use animation_types::Extrapolation;
use editor_api::PanelContext;
use editor_api::egui::Ui;

impl Canvas {
    /// Does what the user asks for. Nothing is done while keys are moved.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `action` - What to do.
    pub fn act(
        &mut self,
        ui: &Ui,
        ctx: &mut PanelContext,
        session: &mut Session,
        shown: &Shown,
        action: Do,
    ) {
        if session.is_moving() {
            return;
        }
        let mouse = ui.ctx().pointer_latest_pos();
        let mouse = mouse.unwrap_or(self.area.center());
        let timeline = timeline::of(ctx.world).1;
        match action {
            Do::SelectAll => self.select_each(session, shown, |_| true),
            Do::SelectNone => self.select_each(session, shown, |_| false),
            Do::Invert => self.select_each(session, shown, |was_in| !was_in),
            Do::Move => self.start(ctx, session, shown, Kind::Move, mouse),
            Do::Duplicate => self.start(ctx, session, shown, Kind::Duplicate, mouse),
            Do::Scale => {
                let pivot = self.pivot(shown, session);
                self.start(ctx, session, shown, Kind::Scale(pivot), mouse);
            }
            Do::Delete => self.delete_keys(ctx, session, shown),
            Do::Change(change) => self.change_keys(ctx, session, shown, change),
            Do::Copy => self.copy_keys(ui, ctx, session),
            Do::Paste => paste_keys(ctx, session),
            Do::Insert => self.insert_keys(ctx, session, shown),
            Do::Extrapolate(extrapolation) => {
                self.extrapolate(ctx, session, shown, extrapolation);
            }
            Do::ViewAll => self.fit(shown, session, false),
            Do::ViewSelected => self.fit(shown, session, true),
            Do::Play => session.toggle_play(),
            Do::First => session.go_to(timeline.start as f32),
            Do::Last => session.go_to(timeline.end as f32),
            Do::PreviousFrame => session.go_to((session.frame - 1.0).ceil()),
            Do::NextFrame => session.go_to((session.frame + 1.0).floor()),
            Do::PreviousKey => self.go_to_neighbor(session, shown, false),
            Do::NextKey => self.go_to_neighbor(session, shown, true),
            Do::Open(menu) => self.menu = Some((menu, mouse)),
        }
    }

    /// Removes the selected keys.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    fn delete_keys(&self, ctx: &mut PanelContext, session: &Session, shown: &Shown) {
        let keys = CurveKeys::list(&self.free_keys(shown, session));
        if !keys.is_empty() {
            ctx.commands.act(&DeleteKeys { keys });
        }
    }

    /// Changes the interpolation, the easing or the handles of the selected keys.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `change` - The change.
    fn change_keys(
        &self,
        ctx: &mut PanelContext,
        session: &Session,
        shown: &Shown,
        change: KeyChange,
    ) {
        let keys = CurveKeys::list(&self.free_keys(shown, session));
        if !keys.is_empty() {
            let new = ChangeKeys::default().with(change);
            ctx.commands.act(&ChangeKeys { keys, ..new });
        }
    }

    /// Copies the selected keys. They also give a text to the clipboard: without one, the system
    /// does not tell when the user pastes.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    fn copy_keys(&self, ui: &Ui, ctx: &PanelContext, session: &mut Session) {
        session.copied = copy(ctx.world, &self.chosen_keys(session));
        if !session.copied.is_empty() {
            let keys = session.copied.iter();
            let lines = keys.map(|it| format!("{}\t{}", it.key.frame, it.key.value));
            ui.copy_text(lines.collect::<Vec<_>>().join("\n"));
        }
    }

    /// Adds a key at the current frame, with the values that the objects have.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    fn insert_keys(&self, ctx: &mut PanelContext, session: &Session, shown: &Shown) {
        let properties = self.wanted(ctx, session, shown);
        if !properties.is_empty() {
            ctx.commands.act(&InsertKeys {
                properties,
                frame: Some(session.key_frame()),
                ..InsertKeys::default()
            });
        }
    }

    /// Chooses what curves do before their first key and after their last one: the selected curves,
    /// or those of the selected keys.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `extrapolation` - What they do there.
    fn extrapolate(
        &self,
        ctx: &mut PanelContext,
        session: &Session,
        shown: &Shown,
        extrapolation: Extrapolation,
    ) {
        let curves = CurveOf::list(&self.chosen_curves(shown, session));
        if !curves.is_empty() {
            ctx.commands.act(&ChangeCurves {
                curves,
                extrapolation: Some(extrapolation),
                ..ChangeCurves::default()
            });
        }
    }

    /// Goes to the closest frame that has a key, if there is one on this side.
    ///
    /// # Arguments
    ///
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `is_next` - Whether to go after the current frame, and not before.
    fn go_to_neighbor(&self, session: &mut Session, shown: &Shown, is_next: bool) {
        if let Some(frame) = self.neighbor(shown, session, is_next) {
            session.go_to(frame);
        }
    }
}

/// Adds the copied keys from the current frame. Those of a single object go to the selected
/// objects, and those of several ones go back to their own. If nothing is selected, they all go
/// back to their own.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
fn paste_keys(ctx: &mut PanelContext, session: &Session) {
    let goals = ctx.selection.entities();
    let curves = paste(ctx.world, &session.copied, goals, session.key_frame());
    if !curves.is_empty() {
        ctx.commands.act(&SetKeys { curves });
    }
}
