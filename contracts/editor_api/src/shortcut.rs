use egui::{Key, Ui};

/// Whether the user just pressed a key that is a shortcut by itself. Not while writing,
/// holding the mouse, or with a dialog in front.
pub fn is_shortcut_pressed(ui: &Ui, key: Key) -> bool {
    let is_busy = ui.ctx().text_edit_focused() || ui.memory(|it| it.top_modal_layer().is_some());
    let is_pressed = |input: &egui::InputState| {
        input.key_pressed(key) && input.modifiers.is_none() && !input.pointer.any_down()
    };
    !is_busy && ui.input(is_pressed)
}
