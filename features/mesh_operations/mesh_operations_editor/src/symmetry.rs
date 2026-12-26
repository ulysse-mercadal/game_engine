//! Changes the other side of the mesh too, for the operations that move vertices.

use crate::change::SYMMETRY;
use crate::kept::{keep, kept};
use bevy_reflect::Reflect;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, Property, axis_toggles, check_row, tool_with_options, tr};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, FieldLook, ToolbarPart,
};
use engine_api::ResourceMap;
use engine_api::ecs::{Component, Value};
use modeling_editor_types::MODELING;
use serde_json::json;

const LABEL: &str = "Symmetry";
const NAMES: [&str; 3] = ["x", "y", "z"];

/// Changes how the operations that move vertices also move those of the other side of the mesh, the opposite
/// way. Without any setting, turns it on along X, or off. This is not undone.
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

impl Action for ToggleSymmetry {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let mut sides = Sides::kept(ctx.session);
        let asked = [self.x, self.y, self.z];
        let is_toggle = asked == [None; 3] && self.stays_on_side.is_none();
        sides.axes = match is_toggle {
            true => [!sides.is_on(), false, false],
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
        49
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let name = tr(LABEL);
        let help = tr("Symmetry: change the other side of the mesh too");
        let sides = Sides::kept(ctx.session);
        let mut change = None;
        let is_on = sides.is_on();
        let is_clicked = tool_with_options(ui, Icon::Symmetry, name, help, is_on, |ui| {
            change = sides.ui(ui);
        });
        if let Some(change) = change.or(is_clicked.then(ToggleSymmetry::default)) {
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
        let label = tr("Axes");
        let field = |ui: &mut Ui| axis_toggles(ui, label, self.axes.map(Some));
        let axis = Property::new(label).show(ui, field).0;
        let of = |index: usize| (axis == Some(index)).then(|| !self.axes[index]);
        let name = tr("Do not go across");
        let field = |ui: &mut Ui| check_row(ui, name, self.stays_on_side);
        let is_checked = Property::new(name).show(ui, field).0;
        let change = ToggleSymmetry {
            x: of(0),
            y: of(1),
            z: of(2),
            stays_on_side: is_checked.then_some(!self.stays_on_side),
        };
        (axis.is_some() || is_checked).then_some(change)
    }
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
