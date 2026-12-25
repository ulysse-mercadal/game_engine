//! Reads the gamepads of the computer, for the programs that run a game.

use engine_api::{Gamepad, GamepadButton, Input};
use gilrs::{Axis, Button, Event, EventType, Gilrs};
use glam::Vec2;

/// Gamepads that are connected, now or later.
pub struct Gamepads(Gilrs);

impl Gamepads {
    /// Opens the gamepads of the computer.
    ///
    /// # Errors
    ///
    /// Fails on a system where they cannot be read.
    pub fn new() -> Result<Self, String> {
        Gilrs::new().map(Self).map_err(|error| error.to_string())
    }

    /// Puts what happened since the last call in the input of the game.
    ///
    /// # Arguments
    ///
    /// * `input` - The input of the game.
    pub fn read(&mut self, input: &mut Input) {
        while let Some(Event { id, event, .. }) = self.0.next_event() {
            let gamepad = input.gamepads.entry(number(id)).or_default();
            match event {
                EventType::ButtonPressed(button, _) => {
                    change(button, |it| gamepad.buttons.press(it))
                }
                EventType::ButtonReleased(button, _) => {
                    change(button, |it| gamepad.buttons.release(it));
                }
                _ => {}
            }
        }
        let is_connected = |wanted| self.0.gamepads().any(|(id, _)| number(id) == wanted);
        input.gamepads.retain(|id, _| is_connected(*id));
        for (id, state) in self.0.gamepads() {
            let gamepad = input.gamepads.entry(number(id)).or_default();
            follow(&state, gamepad);
        }
    }

    /// Forgets what happened, while the game is not the one that listens.
    pub fn skip(&mut self) {
        while self.0.next_event().is_some() {}
    }
}

/// What identifies a gamepad for the game.
///
/// # Arguments
///
/// * `id` - The gamepad.
fn number(id: gilrs::GamepadId) -> u32 {
    usize::from(id) as u32
}

/// Copies the sticks and the triggers, which have a position rather than being up or
/// down.
///
/// # Arguments
///
/// * `state` - The gamepad.
/// * `gamepad` - What the game sees of it.
fn follow(state: &gilrs::Gamepad, gamepad: &mut Gamepad) {
    let stick = |x, y| Vec2::new(state.value(x), state.value(y));
    let trigger = |button| state.button_data(button).map_or(0.0, |data| data.value());
    gamepad.left_stick = stick(Axis::LeftStickX, Axis::LeftStickY);
    gamepad.right_stick = stick(Axis::RightStickX, Axis::RightStickY);
    gamepad.left_trigger = trigger(Button::LeftTrigger2);
    gamepad.right_trigger = trigger(Button::RightTrigger2);
}

/// Changes a button of the game. Does nothing for one that games cannot use.
///
/// # Arguments
///
/// * `button` - The button of the gamepad.
/// * `change` - What to do with the button of the game.
fn change(button: Button, change: impl FnOnce(GamepadButton)) {
    let button = match button {
        Button::South => GamepadButton::South,
        Button::East => GamepadButton::East,
        Button::North => GamepadButton::North,
        Button::West => GamepadButton::West,
        Button::LeftTrigger => GamepadButton::LeftShoulder,
        Button::RightTrigger => GamepadButton::RightShoulder,
        Button::LeftTrigger2 => GamepadButton::LeftTrigger,
        Button::RightTrigger2 => GamepadButton::RightTrigger,
        Button::LeftThumb => GamepadButton::LeftStick,
        Button::RightThumb => GamepadButton::RightStick,
        Button::Select => GamepadButton::Select,
        Button::Start => GamepadButton::Start,
        Button::Mode => GamepadButton::Home,
        Button::DPadUp => GamepadButton::Up,
        Button::DPadDown => GamepadButton::Down,
        Button::DPadLeft => GamepadButton::Left,
        Button::DPadRight => GamepadButton::Right,
        Button::C | Button::Z | Button::Unknown => return,
    };
    change(button);
}
