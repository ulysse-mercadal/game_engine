use ecs::Resource;
use glam::Vec2;
use std::collections::{BTreeMap, HashSet};
use std::hash::Hash;

/// What the player does with the keyboard, the mouse and gamepads.
///
/// The program fills it before each frame. Keys that went down or up are only known during
/// that frame, in which [`Phase::Fixed`](ecs::Phase::Fixed) may not run: read them in
/// another phase, and leave what to do in a component.
#[derive(Resource, Clone, Debug, Default)]
#[resource(id = "engine.input")]
pub struct Input {
    pub keys: Buttons<Key>,
    pub mouse: Mouse,
    /// Those that are connected. A gamepad keeps its number, even when it comes back.
    pub gamepads: BTreeMap<u32, Gamepad>,
}

impl Mouse {
    /// How much a wheel that counts in pixels turns for one line.
    pub const LINE: f32 = 50.0;
}

impl Input {
    /// Forgets what only lasts for one frame.
    pub fn end_frame(&mut self) {
        self.keys.end_frame();
        self.mouse.buttons.end_frame();
        self.mouse.motion = Vec2::ZERO;
        self.mouse.scroll = Vec2::ZERO;
        for gamepad in self.gamepads.values_mut() {
            gamepad.buttons.end_frame();
        }
    }

    /// For when the player goes to another window, and lets go of keys there.
    pub fn release_all(&mut self) {
        self.keys.release_all();
        self.mouse.buttons.release_all();
        self.mouse.position = None;
        for gamepad in self.gamepads.values_mut() {
            gamepad.release_all();
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Mouse {
    pub buttons: Buttons<MouseButton>,
    /// In the image of the game, from (0, 0) at the top left to (1, 1). `None` outside.
    pub position: Option<Vec2>,
    /// How much it moved since the last frame, in pixels, even against a side of the screen.
    /// Goes to the right and down.
    pub motion: Vec2,
    /// In lines, to the right and up.
    pub scroll: Vec2,
}

/// Sticks go to the right and up, from -1 to 1. Triggers go from 0 to 1.
#[derive(Clone, Debug, Default)]
pub struct Gamepad {
    pub buttons: Buttons<GamepadButton>,
    pub left_stick: Vec2,
    pub right_stick: Vec2,
    pub left_trigger: f32,
    pub right_trigger: f32,
}

impl Gamepad {
    fn release_all(&mut self) {
        let mut buttons = std::mem::take(&mut self.buttons);
        buttons.release_all();
        *self = Self {
            buttons,
            ..Self::default()
        };
    }
}

/// Asked by the game to the program.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[resource(id = "engine.cursor")]
pub struct Cursor {
    /// Hides the cursor and keeps it in the window, for a game that looks around with the
    /// mouse.
    pub is_captured: bool,
}

/// Those that are down, among the ones of a device.
#[derive(Clone, Debug)]
pub struct Buttons<B> {
    held: HashSet<B>,
    pressed: HashSet<B>,
    released: HashSet<B>,
}

impl<B> Default for Buttons<B> {
    fn default() -> Self {
        Self {
            held: HashSet::new(),
            pressed: HashSet::new(),
            released: HashSet::new(),
        }
    }
}

impl<B: Copy + Eq + Hash> Buttons<B> {
    /// Whether it is down.
    ///
    /// # Arguments
    ///
    /// * `button` - The button.
    pub fn is_held(&self, button: B) -> bool {
        self.held.contains(&button)
    }

    /// Whether it went down during this frame, even if it is up again.
    ///
    /// # Arguments
    ///
    /// * `button` - The button.
    pub fn is_pressed(&self, button: B) -> bool {
        self.pressed.contains(&button)
    }

    /// Whether it went up during this frame.
    ///
    /// # Arguments
    ///
    /// * `button` - The button.
    pub fn is_released(&self, button: B) -> bool {
        self.released.contains(&button)
    }

    /// -1 while the first one is held, 1 for the second one, and 0 for none or both.
    ///
    /// # Arguments
    ///
    /// * `negative` - The first button.
    /// * `positive` - The second one.
    pub fn axis(&self, negative: B, positive: B) -> f32 {
        let value = |button| f32::from(u8::from(self.is_held(button)));
        value(positive) - value(negative)
    }

    /// Tells that a button went down. The system repeats a key that stays down, which
    /// changes nothing here.
    ///
    /// # Arguments
    ///
    /// * `button` - The button.
    pub fn press(&mut self, button: B) {
        if self.held.insert(button) {
            self.pressed.insert(button);
        }
    }

    /// Tells that a button went up.
    ///
    /// # Arguments
    ///
    /// * `button` - The button.
    pub fn release(&mut self, button: B) {
        if self.held.remove(&button) {
            self.released.insert(button);
        }
    }

    /// Tells that every button went up, for example because the window lost the focus.
    pub fn release_all(&mut self) {
        self.released.extend(self.held.drain());
    }

    /// Forgets what went down or up during the frame. What is held stays so.
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.released.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

/// A button of a gamepad, named after its place: South is A on an Xbox and a cross on a
/// PlayStation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GamepadButton {
    South,
    East,
    West,
    North,
    LeftShoulder,
    RightShoulder,
    /// Pressed when the trigger is down enough.
    LeftTrigger,
    RightTrigger,
    /// Pressed by pushing on the stick.
    LeftStick,
    RightStick,
    Select,
    Start,
    Home,
    Up,
    Down,
    Left,
    Right,
}

macro_rules! keys {
    ($(#[$attribute:meta])* $($name:ident,)*) => {
        $(#[$attribute])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Key {
            $($name,)*
        }

        impl Key {
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            /// For files and scripts. It never changes.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }

            /// The key that has this [name](Self::name). `None` if there is none.
            ///
            /// # Arguments
            ///
            /// * `name` - Name of the key, with the same capitals.
            pub fn from_name(name: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|key| key.name() == name)
            }
        }
    };
}

keys! {
    /// A key, named after what it writes on an American keyboard. It is a place rather than a
    /// letter: W is Z on a French one, so W, A, S and D are together everywhere.
    A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    Num0, Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    Up, Down, Left, Right,
    Escape, Tab, CapsLock, Space, Enter, Backspace,
    Insert, Delete, Home, End, PageUp, PageDown,
    ShiftLeft, ShiftRight, ControlLeft, ControlRight,
    AltLeft, AltRight, SuperLeft, SuperRight,
    Backquote, Minus, Equals, BracketLeft, BracketRight, Backslash,
    Semicolon, Quote, Comma, Period, Slash,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_press_is_seen() {
        let mut keys = Buttons::default();
        keys.press(Key::Space);
        keys.release(Key::Space);
        assert!(keys.is_pressed(Key::Space) && keys.is_released(Key::Space));
        assert!(!keys.is_held(Key::Space));
        keys.end_frame();
        assert!(!keys.is_pressed(Key::Space) && !keys.is_released(Key::Space));
    }

    #[test]
    fn a_gamepad_is_let_go_of() {
        let mut input = Input::default();
        let gamepad = input.gamepads.entry(0).or_default();
        gamepad.buttons.press(GamepadButton::South);
        gamepad.left_stick = Vec2::X;
        input.end_frame();
        input.release_all();
        let gamepad = &input.gamepads[&0];
        assert!(gamepad.buttons.is_released(GamepadButton::South));
        assert_eq!(gamepad.left_stick, Vec2::ZERO);
    }

    #[test]
    fn a_key_that_stays_down_is_pressed_once() {
        let mut keys = Buttons::default();
        keys.press(Key::D);
        keys.end_frame();
        keys.press(Key::D);
        assert!(!keys.is_pressed(Key::D));
        assert_eq!(keys.axis(Key::A, Key::D), 1.0);
        keys.press(Key::A);
        assert_eq!(keys.axis(Key::A, Key::D), 0.0);
        keys.release_all();
        assert!(keys.is_released(Key::A) && !keys.is_held(Key::D));
    }
}
