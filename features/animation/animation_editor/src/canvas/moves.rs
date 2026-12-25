//! Moves the selected keys, until the user accepts it or not.

use super::Canvas;
use crate::edit::Edit;
use crate::session::Session;
use crate::shown::Shown;
use crate::transform::{Direction, Kind, Pull, Transform};
use editor_api::egui::{Align2, Event, FontId, Key, PointerButton, Pos2, Ui};
use editor_api::ui_kit::{Theme, line_text};
use editor_api::{GameState, PanelContext};
use glam::vec2;

impl Canvas {
    /// Starts to change the selected keys, until the user accepts it or not. Nothing
    /// starts during the game, or without keys that can change.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `kind` - What the mouse does to them.
    /// * `origin` - Where the mouse starts, on the screen.
    pub(super) fn start(
        &mut self,
        ctx: &PanelContext,
        session: &mut Session,
        shown: &Shown,
        kind: Kind,
        origin: Pos2,
    ) {
        if ctx.game != GameState::Stopped {
            return;
        }
        let original = Edit::of_keys(ctx.world, &self.free_keys(shown, session));
        let factors = shown.channels.iter();
        let factors = factors.map(|it| ((it.entity, it.curve.target.clone()), it.factor));
        let mut transform = Transform::new(kind, original, factors.collect(), self.point(origin));
        if !self.has_values {
            transform.only = Some(Direction::Time);
        }
        if transform.is_possible(ctx.world) {
            self.before.clone_from(&session.keys);
            session.moves(true);
            self.transform = Some(transform);
        }
    }

    /// Shows what is being moved, until the user accepts it or not.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    pub(super) fn go_on(&mut self, ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session) {
        let taken = self.transform.take();
        let Some(mut transform) = taken.filter(|it| it.is_possible(ctx.world)) else {
            return;
        };
        listen(ui, &mut transform, self.has_values);
        let is_pressed = |key| ui.input(|input| input.key_pressed(key));
        let clicked = |button| ui.input(|input| input.pointer.button_pressed(button));
        let is_released = ui.input(|input| !input.pointer.primary_down());
        let is_cancelled = is_pressed(Key::Escape) || clicked(PointerButton::Secondary);
        let is_accepted = match transform.is_held {
            true => is_released,
            false => clicked(PointerButton::Primary) || is_pressed(Key::Enter),
        };
        let mouse = ui.ctx().pointer_latest_pos().unwrap_or_default();
        let pull = Pull {
            mouse: self.point(mouse),
            units: vec2(1.0 / self.time.scale, 1.0 / self.value.scale),
            snaps: !ui.input(|input| input.modifiers.command),
        };
        self.describe(ui, &transform, pull);
        match is_cancelled {
            true => session.select(self.before.clone()),
            false => transform.act(pull, ctx, is_accepted),
        }
        session.moves(!is_cancelled && !is_accepted);
        match is_cancelled || is_accepted {
            true => self.is_released = false,
            false => self.transform = Some(transform),
        }
        ui.request_repaint();
    }

    /// Writes how far keys are moved, in a corner.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the area is drawn.
    /// * `transform` - What is being done.
    /// * `pull` - What the mouse and the keyboard say.
    fn describe(&self, ui: &Ui, transform: &Transform, pull: Pull) {
        let text = transform.describe(pull);
        let theme = Theme::of(ui);
        let place = self.area.shrink(8.0);
        let place = place.with_max_y(place.top() + 18.0);
        let font = FontId::monospace(11.0);
        line_text(ui, place, &text, font, theme.text, Align2::LEFT_CENTER);
    }
}

/// Follows the keyboard while keys are moved: X and Y keep a single direction, and
/// digits write a number.
///
/// # Arguments
///
/// * `ui` - Where the area is drawn.
/// * `transform` - What is being done.
/// * `has_values` - Whether values can change too.
fn listen(ui: &Ui, transform: &mut Transform, has_values: bool) {
    let is_pressed = |key| ui.input(|input| input.key_pressed(key));
    if has_values && !matches!(transform.kind, Kind::Handle(..)) {
        for (key, direction) in [(Key::X, Direction::Time), (Key::Y, Direction::Value)] {
            if is_pressed(key) {
                let other = Some(direction).filter(|it| transform.only != Some(*it));
                transform.only = other;
            }
        }
    }
    if is_pressed(Key::Backspace) {
        transform.typed.pop();
    }
    ui.input(|input| {
        for event in &input.events {
            if let Event::Text(text) = event {
                let text = text.replace(',', ".");
                let is_number = |letter: char| letter.is_ascii_digit() || "-.".contains(letter);
                transform
                    .typed
                    .extend(text.chars().filter(|it| is_number(*it)));
            }
        }
    });
}
