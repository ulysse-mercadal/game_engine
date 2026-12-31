//! The keys that the user presses over the view.

use editor_api::KeypadKey;
use editor_api::egui::{Event, FocusDirection, Key, KeyboardShortcut, Modifiers, Popup, Pos2, Ui};
use editor_api::ui_kit::shortcut_text;

/// The system turns these keys into events of their own.
const COPY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::C);
const PASTE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::V);

/// Whether keys are for the view: not while the user writes, holds the mouse, or looks at a
/// menu or a dialog.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
pub fn are_free(ui: &Ui) -> bool {
    let has_dialog = ui.memory(|memory| memory.top_modal_layer().is_some());
    let is_writing = ui.ctx().text_edit_focused();
    let is_held = ui.input(|input| input.pointer.any_down());
    !has_dialog && !is_writing && !is_held && !Popup::is_any_open(ui.ctx())
}

/// Whether the user just pressed one of some keys, with exactly these modifiers. The digits of the numeric keypad
/// are for the view. The caller knows that [keys are free](are_free).
///
/// Shift does not count for a plus that is not on the numeric keypad: most keyboards need it to
/// write this sign. With Alt, the key of the equals sign is a plus too: macOS replaces both signs by another one, and only
/// tells which key it is.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `shortcuts` - The keys.
pub fn is_pressed(ui: &Ui, shortcuts: &[KeyboardShortcut]) -> bool {
    let is_one = |event: &Event| match event {
        _ if KeypadKey::of(event).is_some() => false,
        Event::Key {
            key,
            pressed: true,
            repeat: false,
            modifiers,
            physical_key,
        } => {
            let is_plus = *key == Key::Plus || *key == Key::Equals && modifiers.alt;
            let is_written = is_plus && *physical_key == Some(Key::Equals);
            let key = if is_written { Key::Plus } else { *key };
            let held = Modifiers {
                shift: modifiers.shift && !is_written,
                ..*modifiers
            };
            shortcuts.iter().any(|shortcut| {
                shortcut.logical_key == key && held.matches_exact(shortcut.modifiers)
            })
        }
        Event::Copy => shortcuts.contains(&COPY),
        Event::Paste(_) => shortcuts.contains(&PASTE),
        _ => false,
    };
    ui.input(|input| input.events.iter().any(is_one))
}

/// Whether the user just pressed a key, without modifiers.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `key` - The key.
pub fn is_key_pressed(ui: &Ui, key: Key) -> bool {
    is_pressed(ui, &[KeyboardShortcut::new(Modifiers::NONE, key)])
}

/// Forgets which control the keys are for: Tab would go from one to another, and Enter would
/// click it.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
pub fn leave_controls(ui: &Ui) {
    ui.memory_mut(|memory| {
        memory.move_focus(FocusDirection::None);
        if let Some(focused) = memory.focused() {
            memory.surrender_focus(focused);
        }
    });
}

/// Where the user pressed the mouse. If they released it already, in the same frame, it is where they did.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
pub fn pressed_at(ui: &Ui) -> Option<Pos2> {
    ui.input(|input| input.pointer.press_origin().or(input.pointer.latest_pos()))
}

/// What the user reads for the first of some keys. Empty if there is none.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `shortcuts` - The keys.
pub fn name(ui: &Ui, shortcuts: &[KeyboardShortcut]) -> String {
    let first = shortcuts.first();
    first.map_or(String::new(), |first| shortcut_text(ui, first))
}
