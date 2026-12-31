//! Keeps the clicks and the keys of the user from what actions are changing.

use crate::Editor;
use crate::menus::UNDO;
use editor_api::egui::{Context, Event, Modifiers, Plugin, PointerButton, Pos2, RawInput};
use editor_api::ui_kit::size;

/// Takes away what would start a change, before the window reads it. What only moves the view goes
/// through, and so does what takes the actions back.
#[derive(Default)]
struct Guard {
    is_closed: bool,
    /// The bars at the top, which refuse by themselves what cannot be done.
    bars: f32,
    /// Something was taken away since the last frame.
    has_refused: bool,
}

impl Plugin for Guard {
    fn debug_name(&self) -> &'static str {
        "action guard"
    }

    fn input_hook(&mut self, _: &Context, input: &mut RawInput) {
        if !self.is_closed {
            return;
        }
        let count = input.events.len();
        input.events.retain(|event| !self.refuses(event));
        self.has_refused |= input.events.len() < count;
    }
}

impl Guard {
    /// Whether an event could start a change.
    ///
    /// # Arguments
    ///
    /// * `event` - What the user did.
    fn refuses(&self, event: &Event) -> bool {
        match event {
            Event::PointerButton {
                pos,
                button,
                modifiers,
                ..
            } => is_press(event) && !self.lets(*pos, *button, *modifiers),
            Event::Key { key, modifiers, .. } => {
                let is_undo = *key == UNDO.logical_key && modifiers.matches_exact(UNDO.modifiers);
                is_press(event) && !is_undo
            }
            _ => is_press(event),
        }
    }

    /// Whether a button of the mouse can be pressed.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the mouse is.
    /// * `button` - The button.
    /// * `modifiers` - The keys that are held with it.
    fn lets(&self, place: Pos2, button: PointerButton, modifiers: Modifiers) -> bool {
        let moves_view = match button {
            PointerButton::Middle => true,
            PointerButton::Secondary => modifiers.is_none(),
            _ => modifiers.alt,
        };
        moves_view || place.y < self.bars
    }
}

/// Whether the user presses or writes something.
///
/// # Arguments
///
/// * `event` - What happened.
fn is_press(event: &Event) -> bool {
    match event {
        Event::PointerButton { pressed, .. } | Event::Key { pressed, .. } => *pressed,
        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_) => true,
        _ => false,
    }
}

impl Editor {
    /// Refuses the clicks and the keys of the next frame while actions are being run, and tells why
    /// for those of this one. A game that has the keyboard keeps it, and so does a dialog, over
    /// everything else.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn guard_scene(&mut self, ctx: &Context) {
        let guard = ctx.plugin_or_default::<Guard>();
        let has_refused = std::mem::take(&mut guard.lock().has_refused);
        if has_refused {
            self.can_change();
        }
        let mut guard = guard.lock();
        guard.is_closed =
            self.is_running_actions() && self.captured.is_none() && self.dialog.is_none();
        let top = ctx.content_rect().top();
        guard.bars = top + size::MENU_BAR + size::GAP + size::TOOLBAR;
    }

    /// Whether the user just pressed or wrote something, which this frame may start a change with.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub(crate) fn is_pressing(&self, ctx: &Context) -> bool {
        ctx.input(|input| input.events.iter().any(is_press))
    }
}
