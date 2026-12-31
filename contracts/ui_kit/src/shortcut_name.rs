use crate::{tr, tr_with};
use egui::{Key, KeyboardShortcut, Modifiers, Ui};

/// What the user reads for some keys, as they are written on the keyboard. Those of a Mac have a sign each.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `shortcut` - The keys.
pub fn shortcut_text(ui: &Ui, shortcut: &KeyboardShortcut) -> String {
    if ui.ctx().os().is_mac() {
        let text = ui.ctx().format_shortcut(shortcut);
        return text.replace("Delete", tr("Del"));
    }
    let held = modifiers_text(ui, shortcut.modifiers);
    match held.as_str() {
        "" => key_text(shortcut.logical_key).to_owned(),
        _ => format!("{held} {}", key_text(shortcut.logical_key)),
    }
}

/// What the user reads for the keys to hold, before the one to press or a click. Empty without any.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `held` - The keys to hold.
pub fn modifiers_text(ui: &Ui, held: Modifiers) -> String {
    let command = if ui.ctx().os().is_mac() {
        "Cmd"
    } else {
        "Ctrl"
    };
    let all = [
        (held.command || held.ctrl, tr(command)),
        (held.alt, tr("Alt")),
        (held.shift, tr("Shift")),
    ];
    let names = all.into_iter().filter(|(is_held, _)| *is_held);
    let names: Vec<_> = names.map(|(_, name)| name).collect();
    names.join(" ")
}

/// What the user reads for a key of the numeric keypad.
///
/// # Arguments
///
/// * `key` - What is written on it.
/// * `has_command` - Whether Ctrl is held too.
pub fn keypad_text(key: &str, has_command: bool) -> String {
    let key = tr_with("Keypad {key}", &[("key", &key)]);
    match has_command {
        true => format!("{} {key}", tr("Ctrl")),
        false => key,
    }
}

/// What is written on a key.
///
/// # Arguments
///
/// * `key` - The key.
fn key_text(key: Key) -> &'static str {
    match key {
        Key::Escape => tr("Esc"),
        Key::Enter => tr("Enter"),
        Key::Delete => tr("Del"),
        Key::Home => tr("Home"),
        Key::End => tr("End"),
        Key::Space => tr("Space"),
        _ => key.symbol_or_name(),
    }
}
