//! Tells the numeric keypad from the keys above the letters, which egui does not do.

use editor_api::KeypadKey;
use editor_api::egui::{Event, Key};
use eframe::UserEvent;
use std::cell::RefCell;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, StartCause, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::WindowId;

/// The digits and the points that were pressed since the last frame, in order, with the place of those of the keypad.
#[derive(Clone, Default)]
pub struct Presses(Rc<RefCell<Vec<Press>>>);

#[derive(Clone, Copy, Debug)]
struct Press {
    /// What egui takes it for. `None` for the point of the keypad, which it only knows by what it writes.
    physical_key: Option<Key>,
    on_keypad: Option<KeypadKey>,
}

impl Press {
    /// What a key is, if it can be on both parts of the keyboard.
    ///
    /// # Arguments
    ///
    /// * `code` - Where the key is.
    fn of(code: KeyCode) -> Option<Self> {
        const DIGITS: [(KeyCode, KeyCode, Key); 10] = [
            (KeyCode::Digit0, KeyCode::Numpad0, Key::Num0),
            (KeyCode::Digit1, KeyCode::Numpad1, Key::Num1),
            (KeyCode::Digit2, KeyCode::Numpad2, Key::Num2),
            (KeyCode::Digit3, KeyCode::Numpad3, Key::Num3),
            (KeyCode::Digit4, KeyCode::Numpad4, Key::Num4),
            (KeyCode::Digit5, KeyCode::Numpad5, Key::Num5),
            (KeyCode::Digit6, KeyCode::Numpad6, Key::Num6),
            (KeyCode::Digit7, KeyCode::Numpad7, Key::Num7),
            (KeyCode::Digit8, KeyCode::Numpad8, Key::Num8),
            (KeyCode::Digit9, KeyCode::Numpad9, Key::Num9),
        ];
        if code == KeyCode::NumpadDecimal {
            return Some(Self {
                physical_key: None,
                on_keypad: Some(KeypadKey::Point),
            });
        }
        let is_it =
            |(above, on_keypad, _): &(KeyCode, KeyCode, Key)| [*above, *on_keypad].contains(&code);
        let digit = DIGITS.iter().position(is_it)?;
        let (_, on_keypad, key) = DIGITS[digit];
        Some(Self {
            physical_key: Some(key),
            on_keypad: (code == on_keypad).then_some(KeypadKey::Digit(digit as u8)),
        })
    }
}

impl Presses {
    /// Writes the keys of the keypad in the events of a frame.
    ///
    /// # Arguments
    ///
    /// * `events` - The events.
    pub fn mark(&self, events: &mut [Event]) {
        let mut presses = self.0.take().into_iter().peekable();
        for event in events {
            let Event::Key {
                key,
                physical_key,
                pressed: true,
                ..
            } = event
            else {
                continue;
            };
            let is_it = |press: &Press| match press.physical_key {
                Some(known) => *physical_key == Some(known),
                None => {
                    physical_key.is_none() && matches!(key, Key::Period | Key::Comma | Key::Delete)
                }
            };
            if let Some(press) = presses.next_if(is_it) {
                *physical_key = press.on_keypad.map(KeypadKey::mark).or(*physical_key);
            }
        }
    }
}

/// The window, which also tells what is pressed on the keypad.
pub struct WithKeypad<T> {
    pub window: T,
    pub presses: Presses,
}

impl<T: ApplicationHandler<UserEvent>> ApplicationHandler<UserEvent> for WithKeypad<T> {
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let WindowEvent::KeyboardInput { event, .. } = &event
            && event.state == ElementState::Pressed
            && let PhysicalKey::Code(code) = event.physical_key
        {
            self.presses.0.borrow_mut().extend(Press::of(code));
        }
        self.window.window_event(event_loop, id, event);
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.window.resumed(event_loop);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.window.new_events(event_loop, cause);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        self.window.user_event(event_loop, event);
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.window.device_event(event_loop, id, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.window.about_to_wait(event_loop);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.window.suspended(event_loop);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.window.exiting(event_loop);
    }

    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.window.memory_warning(event_loop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::Modifiers;

    #[test]
    fn only_the_keypad_is_marked() {
        let presses = Presses::default();
        let codes = [KeyCode::Digit1, KeyCode::Numpad1, KeyCode::NumpadDecimal];
        presses
            .0
            .borrow_mut()
            .extend(codes.map(|code| Press::of(code).unwrap()));
        let press = |key, physical_key| Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut events = [
            press(Key::Num1, Some(Key::Num1)),
            press(Key::G, Some(Key::G)),
            press(Key::Num1, Some(Key::Num1)),
            press(Key::Period, None),
            press(Key::Num1, Some(Key::Num1)),
        ];
        presses.mark(&mut events);
        let found = events.each_ref().map(KeypadKey::of);
        let one = Some(KeypadKey::Digit(1));
        assert_eq!(found, [None, None, one, Some(KeypadKey::Point), None]);
    }
}
