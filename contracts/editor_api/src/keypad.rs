use egui::{Event, Key, Modifiers, Ui};

/// A key of the numeric keypad. egui does not tell it from the same key above the letters, so the window of the editor
/// writes it in the physical key of the events: it puts one of the function keys that no keyboard has there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeypadKey {
    /// From 0 to 9.
    Digit(u8),
    Point,
}

/// What is written for each digit, then for the point.
const MARKS: [Key; 11] = [
    Key::F25,
    Key::F26,
    Key::F27,
    Key::F28,
    Key::F29,
    Key::F30,
    Key::F31,
    Key::F32,
    Key::F33,
    Key::F34,
    Key::F35,
];

impl KeypadKey {
    /// The key to write in the event.
    pub fn mark(self) -> Key {
        let place = match self {
            Self::Digit(digit) => usize::from(digit).min(9),
            Self::Point => 10,
        };
        MARKS[place]
    }

    /// The key of the keypad that was pressed. `None` for any other key.
    ///
    /// # Arguments
    ///
    /// * `event` - What happened.
    pub fn of(event: &Event) -> Option<Self> {
        let Event::Key {
            physical_key: Some(mark),
            pressed: true,
            ..
        } = event
        else {
            return None;
        };
        match MARKS.iter().position(|it| it == mark)? {
            10 => Some(Self::Point),
            digit => Some(Self::Digit(digit as u8)),
        }
    }

    /// The keys of the keypad that the user just pressed, with those that they held.
    ///
    /// # Arguments
    ///
    /// * `ui` - Any part of the window.
    pub fn pressed(ui: &Ui) -> Vec<(Self, Modifiers)> {
        let read = |event: &Event| {
            let Event::Key { modifiers, .. } = event else {
                return None;
            };
            Some((Self::of(event)?, *modifiers))
        };
        ui.input(|input| input.events.iter().filter_map(read).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keypad_is_told_from_the_keys_above_the_letters() {
        let press = |physical_key| Event::Key {
            key: Key::Num7,
            physical_key: Some(physical_key),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        for key in [KeypadKey::Digit(0), KeypadKey::Digit(7), KeypadKey::Point] {
            assert_eq!(KeypadKey::of(&press(key.mark())), Some(key));
        }
        assert_eq!(KeypadKey::of(&press(Key::Num7)), None);
    }
}
