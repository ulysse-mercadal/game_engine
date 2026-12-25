use egui::{Context, Id, Key, Ui};

/// Tells whether a panel [is busy](crate::Panel::is_busy). For the editor, at each frame.
pub fn set_busy(ctx: &Context, is_busy: bool) {
    ctx.data_mut(|data| data.insert_temp(busy_id(), is_busy));
}

fn is_busy(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp(busy_id())).unwrap_or(false)
}

fn busy_id() -> Id {
    Id::unique("editor.is_busy")
}

/// Whether the user just pressed a key that is a shortcut by itself. Not while writing,
/// holding the mouse, with a dialog in front, or while a panel is busy.
pub fn is_shortcut_pressed(ui: &Ui, key: Key) -> bool {
    let is_busy = is_busy(ui.ctx())
        || ui.ctx().text_edit_focused()
        || ui.memory(|it| it.top_modal_layer().is_some());
    let is_pressed = |input: &egui::InputState| {
        input.key_pressed(key) && input.modifiers.is_none() && !input.pointer.any_down()
    };
    !is_busy && ui.input(is_pressed)
}
