//! What the user can do with the keys of the animation, and its shortcuts.

use crate::edit::KeyChange;
use animation_types::Extrapolation;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit;

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    SelectAll,
    SelectNone,
    Invert,
    Move,
    Scale,
    Duplicate,
    Delete,
    Copy,
    Paste,
    Insert,
    ViewAll,
    ViewSelected,
    Play,
    First,
    Last,
    PreviousFrame,
    NextFrame,
    PreviousKey,
    NextKey,
    Open(KeyMenu),
    Change(KeyChange),
    Extrapolate(Extrapolation),
}

/// Lists that a key opens under the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMenu {
    /// What the right button of the mouse opens.
    Everything,
    Interpolation,
    Easing,
    Handles,
    Extrapolation,
}

const COMMAND: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const NONE: Modifiers = Modifiers::NONE;

/// The first of those that do the same thing is the one that menus show.
const SHORTCUTS: [(Modifiers, Key, Do); 25] = [
    (NONE, Key::A, Do::SelectAll),
    (ALT, Key::A, Do::SelectNone),
    (COMMAND, Key::I, Do::Invert),
    (NONE, Key::G, Do::Move),
    (NONE, Key::S, Do::Scale),
    (SHIFT, Key::D, Do::Duplicate),
    (NONE, Key::X, Do::Delete),
    (NONE, Key::Delete, Do::Delete),
    (NONE, Key::Backspace, Do::Delete),
    (COMMAND, Key::C, Do::Copy),
    (COMMAND, Key::V, Do::Paste),
    (NONE, Key::I, Do::Insert),
    (NONE, Key::T, Do::Open(KeyMenu::Interpolation)),
    (COMMAND, Key::E, Do::Open(KeyMenu::Easing)),
    (NONE, Key::V, Do::Open(KeyMenu::Handles)),
    (SHIFT, Key::E, Do::Open(KeyMenu::Extrapolation)),
    (NONE, Key::Home, Do::ViewAll),
    (NONE, Key::Period, Do::ViewSelected),
    (NONE, Key::Space, Do::Play),
    (SHIFT, Key::ArrowLeft, Do::First),
    (SHIFT, Key::ArrowRight, Do::Last),
    (NONE, Key::ArrowLeft, Do::PreviousFrame),
    (NONE, Key::ArrowRight, Do::NextFrame),
    (NONE, Key::ArrowDown, Do::PreviousKey),
    (NONE, Key::ArrowUp, Do::NextKey),
];

/// Every key that a panel takes from the menus of the editor.
pub fn shortcuts() -> Vec<KeyboardShortcut> {
    let all = SHORTCUTS.iter();
    all.map(|(modifiers, key, _)| KeyboardShortcut::new(*modifiers, *key))
        .collect()
}

/// What the menus write beside an entry. Empty if it has no shortcut.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `action` - What the entry does.
pub fn shortcut_text(ui: &Ui, action: &Do) -> String {
    let mut all = SHORTCUTS.iter();
    let found = all.find(|(_, _, other)| other == action);
    found.map_or_else(String::new, |(modifiers, key, _)| {
        ui_kit::shortcut_text(ui, &KeyboardShortcut::new(*modifiers, *key))
    })
}

/// What the user just asked for with the keyboard.
///
/// The system turns copying and pasting into events of their own. Cutting does nothing
/// here.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
pub fn pressed(ui: &Ui) -> Option<Do> {
    use editor_api::egui::Event;
    ui.input_mut(|input| {
        let clipboard = input
            .events
            .iter()
            .position(|event| matches!(event, Event::Copy | Event::Paste(_)));
        if let Some(event) = clipboard {
            return match input.events.remove(event) {
                Event::Copy => Some(Do::Copy),
                _ => Some(Do::Paste),
            };
        }
        let mut all = SHORTCUTS.iter();
        let found = all.find(|(modifiers, key, _)| {
            input.modifiers.matches_exact(*modifiers) && input.consume_key(*modifiers, *key)
        });
        found.map(|(_, _, action)| action.clone())
    })
}
