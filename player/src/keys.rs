//! The names that the window gives to keys and buttons.

use engine_api::{Key, MouseButton};
use winit::event::MouseButton as WindowButton;
use winit::keyboard::KeyCode;

/// The key of the engine for a key of the window. `None` if games cannot use it.
///
/// # Arguments
///
/// * `code` - The key of the window.
pub fn find_key(code: KeyCode) -> Option<Key> {
    macro_rules! table {
        ($($theirs:ident $ours:ident)*) => {
            match code {
                $(KeyCode::$theirs => Some(Key::$ours),)*
                _ => None,
            }
        };
    }
    table! {
        KeyA A KeyB B KeyC C KeyD D KeyE E KeyF F KeyG G KeyH H KeyI I KeyJ J KeyK K KeyL L KeyM M
        KeyN N KeyO O KeyP P KeyQ Q KeyR R KeyS S KeyT T KeyU U KeyV V KeyW W KeyX X KeyY Y KeyZ Z
        Digit0 Num0 Digit1 Num1 Digit2 Num2 Digit3 Num3 Digit4 Num4
        Digit5 Num5 Digit6 Num6 Digit7 Num7 Digit8 Num8 Digit9 Num9
        Numpad0 Num0 Numpad1 Num1 Numpad2 Num2 Numpad3 Num3 Numpad4 Num4
        Numpad5 Num5 Numpad6 Num6 Numpad7 Num7 Numpad8 Num8 Numpad9 Num9
        F1 F1 F2 F2 F3 F3 F4 F4 F5 F5 F6 F6 F7 F7 F8 F8 F9 F9 F10 F10 F11 F11 F12 F12
        ArrowUp Up ArrowDown Down ArrowLeft Left ArrowRight Right
        Escape Escape Tab Tab CapsLock CapsLock Space Space Enter Enter NumpadEnter Enter
        Backspace Backspace Insert Insert Delete Delete Home Home End End
        PageUp PageUp PageDown PageDown
        ShiftLeft ShiftLeft ShiftRight ShiftRight ControlLeft ControlLeft ControlRight ControlRight
        AltLeft AltLeft AltRight AltRight SuperLeft SuperLeft SuperRight SuperRight
        Backquote Backquote Minus Minus Equal Equals BracketLeft BracketLeft
        BracketRight BracketRight Backslash Backslash Semicolon Semicolon Quote Quote
        Comma Comma Period Period Slash Slash
    }
}

/// The button of the engine for a button of the window. `None` if games cannot use it.
///
/// # Arguments
///
/// * `button` - The button of the window.
pub fn find_button(button: WindowButton) -> Option<MouseButton> {
    match button {
        WindowButton::Left => Some(MouseButton::Left),
        WindowButton::Middle => Some(MouseButton::Middle),
        WindowButton::Right => Some(MouseButton::Right),
        WindowButton::Back => Some(MouseButton::Back),
        WindowButton::Forward => Some(MouseButton::Forward),
        WindowButton::Other(_) => None,
    }
}
