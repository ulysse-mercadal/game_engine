//! Changes the other side of the mesh too, for the operations that move vertices.

use crate::change::SYMMETRY;
use crate::kept::{keep, kept};
use bevy_reflect::Reflect;
use editor_api::egui::Ui;
use editor_api::ui_kit::{
    ChoiceMark, Drawing, Entry, Icon, ToolPicker, check_line, picture_choice, tr, view,
};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, FieldLook, ToolbarPart,
};
use engine_api::ResourceMap;
use engine_api::ecs::{Component, Resource, Value};
use modeling_editor_types::MODELING;
use serde_json::json;

const LABEL: &str = "Symmetry";
const NAMES: [&str; 3] = ["x", "y", "z"];
const LETTERS: [&str; 3] = ["X", "Y", "Z"];
/// What each axis goes from and to, with its name.
const DIRECTIONS: [(&str, &str); 3] = [
    ("Left and right", "X axis"),
    ("Top and bottom", "Y axis"),
    ("Front and back", "Z axis"),
];

/// Changes how moves, turns, sizes and the other deformations also change the other side of the mesh, the
/// opposite way. What smooths, slides or jostles vertices does not follow it. Without any setting, turns it on along the last axes, or off. This is not undone.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh_operations.symmetry")]
pub struct ToggleSymmetry {
    /// Also changes the vertices that have the opposite X.
    pub x: Option<bool>,
    /// Also changes the vertices that have the opposite Y.
    pub y: Option<bool>,
    /// Also changes the vertices that have the opposite Z.
    pub z: Option<bool>,
    /// Whether vertices never go across the middle, and those that are there stay.
    pub stays_on_side: Option<bool>,
}

/// How the next operations change the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sides {
    axes: [bool; 3],
    stays_on_side: bool,
}

/// The axes that it had before it was turned off.
#[derive(Resource)]
#[resource(id = "mesh_operations.last_axes")]
struct LastAxes([bool; 3]);

impl Default for LastAxes {
    fn default() -> Self {
        Self([true, false, false])
    }
}

impl Action for ToggleSymmetry {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let mut sides = Sides::kept(ctx.session);
        let asked = [self.x, self.y, self.z];
        let is_toggle = asked == [None; 3] && self.stays_on_side.is_none();
        let last = ctx.session.get_or_default::<LastAxes>();
        if sides.is_on() {
            last.0 = sides.axes;
        }
        sides.axes = match is_toggle {
            true if sides.is_on() => [false; 3],
            true => last.0,
            false => [0, 1, 2].map(|axis| asked[axis].unwrap_or(sides.axes[axis])),
        };
        sides.stays_on_side = self.stays_on_side.unwrap_or(sides.stays_on_side);
        sides.keep(ctx.session);
        Ok(())
    }
}

/// How to show the action that changes the symmetry.
pub fn action() -> ActionLook<ToggleSymmetry> {
    let entry = ActionEntry::new(LABEL, ToggleSymmetry::default());
    let look = ActionLook::new(LABEL).field(FieldLook::new("x", "X"));
    let look = look
        .field(FieldLook::new("y", "Y"))
        .field(FieldLook::new("z", "Z"))
        .field(FieldLook::new("stays_on_side", "Do not go across"));
    look.entry(entry.icon(Icon::Symmetry).only_in(MODELING))
}

pub struct SymmetryToggle;

impl ToolbarPart for SymmetryToggle {
    fn order(&self) -> i32 {
        50
    }

    fn follows_others(&self) -> bool {
        true
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let sides = Sides::kept(ctx.session);
        let axes = LETTERS.iter().zip(sides.axes);
        let axes: Vec<_> = axes
            .filter_map(|(letter, is_on)| is_on.then_some(*letter))
            .collect();
        let value = match sides.is_on() {
            true => axes.join(" "),
            false => String::new(),
        };
        let picker = ToolPicker {
            icon: Some(Icon::Symmetry),
            name: tr(LABEL),
            value: &value,
            is_on: sides.is_on(),
            title: tr("Change both sides at once"),
            keys: "",
        };
        let mut change = None;
        picker.show(ui, |ui| change = sides.ui(ui));
        if let Some(change) = change {
            ctx.commands.act(&change);
        }
    }
}

impl Sides {
    /// What was kept for the next operations.
    ///
    /// # Arguments
    ///
    /// * `session` - What the editor remembers.
    fn kept(session: &mut ResourceMap) -> Self {
        let kept = kept(session, SYMMETRY);
        let is_on = |name: &str| kept.and_then(|kept| kept.get(name)?.as_bool());
        Self {
            axes: NAMES.map(|name| is_on(name) == Some(true)),
            stays_on_side: is_on("stays_on_side") != Some(false),
        }
    }

    /// Whether the other side follows.
    fn is_on(self) -> bool {
        self.axes.contains(&true)
    }

    /// Keeps it for the next operations.
    ///
    /// # Arguments
    ///
    /// * `session` - Where it is kept.
    fn keep(self, session: &mut ResourceMap) {
        let mut value = json!({ "stays_on_side": self.stays_on_side });
        for (name, is_on) in NAMES.into_iter().zip(self.axes) {
            value[name] = Value::Bool(is_on);
        }
        keep(session, SYMMETRY, value);
    }

    /// The options, in their window. Returns what the user changes.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    fn ui(self, ui: &mut Ui) -> Option<ToggleSymmetry> {
        let mut change = ToggleSymmetry::default();
        let asked = [&mut change.x, &mut change.y, &mut change.z];
        for (axis, asked) in asked.into_iter().enumerate() {
            let (name, help) = DIRECTIONS[axis];
            let is_on = self.axes[axis];
            let picture = |drawing: &Drawing| two_sides(drawing, axis);
            let mark = ChoiceMark::OneOfSeveral;
            let line = picture_choice(ui, tr(name), tr(help), is_on, mark, picture);
            *asked = line.clicked().then_some(!is_on);
        }
        if self.is_on() {
            Entry::separator(ui);
            let is_checked = check_line(ui, tr("Do not go across"), self.stays_on_side);
            change.stays_on_side = is_checked.then_some(!self.stays_on_side);
        }
        let is_changed = [change.x, change.y, change.z, change.stays_on_side] != [None; 4];
        is_changed.then_some(change)
    }
}

/// Shows two shapes, on both sides of the middle.
///
/// # Arguments
///
/// * `drawing` - The picture.
/// * `axis` - The one that goes from a side to the other.
fn two_sides(drawing: &Drawing, axis: usize) {
    let theme = drawing.theme;
    let (middle, sides) = match axis {
        0 => (
            [[22.0, 5.0], [22.0, 39.0]],
            [
                [[17.0, 12.0], [17.0, 32.0], [6.0, 32.0]],
                [[27.0, 12.0], [38.0, 32.0], [27.0, 32.0]],
            ],
        ),
        1 => (
            [[4.0, 22.0], [40.0, 22.0]],
            [
                [[10.0, 18.0], [22.0, 6.0], [34.0, 18.0]],
                [[10.0, 26.0], [34.0, 26.0], [22.0, 38.0]],
            ],
        ),
        _ => (
            [[8.0, 36.0], [36.0, 8.0]],
            [
                [[8.0, 27.0], [8.0, 9.0], [26.0, 9.0]],
                [[36.0, 17.0], [36.0, 35.0], [18.0, 35.0]],
            ],
        ),
    };
    for corners in sides {
        drawing.shape(&corners, theme.hover, theme.secondary);
    }
    drawing.dashes(&middle, view::AXES[axis]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_comes_back() {
        let mut session = ResourceMap::default();
        let first = Sides::kept(&mut session);
        assert!(!first.is_on() && first.stays_on_side);
        let new = Sides {
            axes: [false, true, true],
            stays_on_side: false,
        };
        new.keep(&mut session);
        assert_eq!(Sides::kept(&mut session), new);
    }
}
