use crate::KeypadKey;
use egui::{Context, Event, Id, Key, Ui};

/// Tells whether a panel [is busy](crate::Panel::is_busy). For the editor, at each frame.
///
/// # Arguments
///
/// * `ctx` - The window.
/// * `is_busy` - Whether one is.
pub fn set_busy(ctx: &Context, is_busy: bool) {
    ctx.data_mut(|data| data.insert_temp(busy_id(), is_busy));
}

/// Whether a panel is busy in this frame.
///
/// # Arguments
///
/// * `ctx` - The window.
fn is_busy(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(busy_id())).unwrap_or(false)
}

fn busy_id() -> Id {
    Id::unique("editor.is_busy")
}

/// Whether the user just pressed a key that is a shortcut by itself. Not while writing,
/// holding the mouse, with a dialog in front, or while a panel is busy. The digits and the point of the [numeric
/// keypad](KeypadKey) do not count.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `key` - The key.
pub fn is_shortcut_pressed(ui: &Ui, key: Key) -> bool {
    let is_busy = is_busy(ui.ctx())
        || ui.ctx().text_edit_focused()
        || ui.memory(|it| it.top_modal_layer().is_some());
    let is_pressed = |input: &egui::InputState| {
        let is_it = |event: &Event| {
            let is_key = matches!(event, Event::Key { key: it, pressed: true, .. } if *it == key);
            is_key && KeypadKey::of(event).is_none()
        };
        let is_pressed = input.events.iter().any(is_it);
        is_pressed && input.modifiers.is_none() && !input.pointer.any_down()
    };
    !is_busy && ui.input(is_pressed)
}
