use editor_api::egui::{Key, Modifiers, Pos2, Ui};
use scene_editor_types::ToolKey;
use std::ops::RangeInclusive;

/// The sizes that a brush can have, in points.
pub const RADIUS: RangeInclusive<f32> = 1.0..=500.0;

/// How many points the mouse moves to go from no strength to all of it.
const WHOLE_STRENGTH: f32 = 200.0;
/// How much larger a brush gets with each press of a key.
const GROWTH: f32 = 1.2;

/// The user moves the mouse to change a value, without holding a button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adjusting {
    pub value: Adjusted,
    pub start: Pos2,
    /// Value to go back to.
    pub old: f32,
    /// The smallest and the largest value.
    pub limits: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjusted {
    Radius,
    Strength,
}

/// What the mouse did to a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adjustment {
    pub value: f32,
    /// The user accepted it, or went back to the old one.
    pub is_over: bool,
}

impl Adjusted {
    /// The smallest and the largest value that a brush usually has.
    pub fn limits(self) -> [f32; 2] {
        match self {
            Self::Radius => [*RADIUS.start(), *RADIUS.end()],
            Self::Strength => [0.0, 1.0],
        }
    }

    /// What the user just asked to change: F for the size, and Shift+F for the strength.
    ///
    /// # Arguments
    ///
    /// * `ui` - what has the keyboard
    pub fn asked(ui: &Ui) -> Option<Self> {
        let keys = [
            (Modifiers::NONE, Self::Radius),
            (Modifiers::SHIFT, Self::Strength),
        ];
        let asked = keys
            .into_iter()
            .find(|(modifiers, _)| is_pressed(ui, *modifiers, Key::F));
        asked.map(|(_, value)| value)
    }
}

impl Adjusting {
    /// The value for where the mouse is now. A click or Enter accepts it, Escape or a right click
    /// gives the old one back.
    ///
    /// # Arguments
    ///
    /// * `ui` - what has the mouse
    pub fn follow(&self, ui: &Ui) -> Adjustment {
        let (pointer, is_done, is_canceled) = ui.input(|input| {
            (
                input.pointer.latest_pos().unwrap_or(self.start),
                input.pointer.primary_pressed() || input.key_pressed(Key::Enter),
                input.key_pressed(Key::Escape) || input.pointer.secondary_pressed(),
            )
        });
        Adjustment {
            value: match is_canceled {
                true => self.old,
                false => self.at(pointer),
            },
            is_over: is_done || is_canceled,
        }
    }

    /// The value for a place of the mouse.
    ///
    /// # Arguments
    ///
    /// * `pointer` - where the mouse is
    fn at(&self, pointer: Pos2) -> f32 {
        let moved = pointer.x - self.start.x;
        let value = match self.value {
            Adjusted::Radius => self.old + moved,
            Adjusted::Strength => self.old + moved / WHOLE_STRENGTH,
        };
        let [smallest, largest] = self.limits;
        value.clamp(smallest, largest)
    }
}

/// How many times larger the user just asked the brush to be, with `[` or `]`. 1 if they did not.
///
/// # Arguments
///
/// * `ui` - what has the keyboard
pub fn resizing(ui: &Ui) -> f32 {
    let keys = [
        (Key::OpenBracket, 1.0 / GROWTH),
        (Key::CloseBracket, GROWTH),
    ];
    let pressed = keys
        .into_iter()
        .filter(|(key, _)| is_pressed(ui, Modifiers::NONE, *key));
    pressed.map(|(_, factor)| factor).product()
}

/// The size of a brush once the user pressed `[` or `]`, if they did.
///
/// # Arguments
///
/// * `ui` - what has the keyboard
/// * `radius` - the size now, in points
pub fn resized(ui: &Ui, radius: f32) -> f32 {
    (radius * resizing(ui)).clamp(*RADIUS.start(), *RADIUS.end())
}

/// The keys that change every brush, for [`ViewTool::keys`](scene_editor_types::ViewTool::keys).
pub const BRUSH_KEYS: [ToolKey; 4] = [
    ToolKey::new(Modifiers::NONE, Key::F, "Size of the brush"),
    ToolKey::new(Modifiers::SHIFT, Key::F, "Strength of the brush"),
    ToolKey::new(Modifiers::NONE, Key::OpenBracket, "Smaller brush"),
    ToolKey::new(Modifiers::NONE, Key::CloseBracket, "Larger brush"),
];

/// Whether the user just pressed a key with exactly these modifiers, not while writing nor
/// while a button of the mouse is down.
///
/// # Arguments
///
/// * `ui` - what has the keyboard
/// * `modifiers` - those that must be held, without any other
/// * `key` - the one to look for
pub fn is_pressed(ui: &Ui, modifiers: Modifiers, key: Key) -> bool {
    let is_busy = ui.ctx().text_edit_focused() || ui.memory(|it| it.top_modal_layer().is_some());
    !is_busy
        && ui.input(|input| {
            let is_exact = input.modifiers.matches_exact(modifiers);
            input.key_pressed(key) && is_exact && !input.pointer.any_down()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;

    #[test]
    fn the_mouse_changes_a_value_within_its_limits() {
        let adjusting = |value, old| Adjusting {
            value,
            start: pos2(100.0, 0.0),
            old,
            limits: value.limits(),
        };
        let radius = adjusting(Adjusted::Radius, 25.0);
        assert_eq!(radius.at(pos2(110.0, 50.0)), 35.0);
        assert_eq!(radius.at(pos2(0.0, 0.0)), 1.0);
        let strength = adjusting(Adjusted::Strength, 0.5);
        assert_eq!(strength.at(pos2(150.0, 0.0)), 0.75);
        assert_eq!(strength.at(pos2(900.0, 0.0)), 1.0);
    }
}
