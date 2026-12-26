//! Turns on the changes around the selection, for the operations that move vertices.

use crate::change::SPREAD;
use crate::kept::{check_length, keep, kept};
use bevy_reflect::Reflect;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Pos2, Sense, Shape, Stroke, Ui, vec2};
use editor_api::ui_kit::{
    Icon, Number, Property, Theme, caption, choice, number, size, tool_with_options, tr,
};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, FieldLook, ToolbarPart,
};
use engine_api::ResourceMap;
use engine_api::ecs::{Component, Resource, Value};
use mesh_tools_types::Fade;
use modeling_editor_types::{MODELING, fade_field};
use serde_json::json;

const LABEL: &str = "Move around the selection too";
const KEY: Key = Key::O;

/// Changes how the operations that move vertices also move those that are close, less and less with the
/// distance. Without any setting, turns it on or off. This is not undone.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh_operations.spread")]
pub struct ToggleSpread {
    /// How far it goes, in the space of the mesh. 0 turns it off.
    pub radius: Option<f32>,
    /// How vertices follow less and less with the distance.
    pub fade: Option<Fade>,
    /// Counts the distance along the edges, so that other parts of the mesh do not move.
    pub follows_edges: Option<bool>,
}

/// How the next operations go around the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Around {
    /// 0 to only move the selection.
    radius: f64,
    fade: Fade,
    follows_edges: bool,
}

/// How far it went before it was turned off.
#[derive(Resource)]
#[resource(id = "mesh_operations.last_radius")]
struct LastRadius(f64);

impl Default for LastRadius {
    fn default() -> Self {
        Self(1.0)
    }
}

impl Action for ToggleSpread {
    fn check(&self, _: &ActionContext) -> Result<(), ActionError> {
        check_length(self.radius)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let old = Around::kept(ctx.session);
        let last = ctx.session.get_or_default::<LastRadius>();
        if old.radius > 0.0 {
            last.0 = old.radius;
        }
        let is_toggle = self.fade.is_none() && self.follows_edges.is_none();
        let radius = match self.radius {
            Some(radius) => f64::from(radius),
            None if is_toggle && old.radius > 0.0 => 0.0,
            None if is_toggle => last.0,
            None => old.radius,
        };
        let new = Around {
            radius,
            fade: self.fade.unwrap_or(old.fade),
            follows_edges: self.follows_edges.unwrap_or(old.follows_edges),
        };
        new.keep(ctx.session);
        Ok(())
    }
}

/// How to show the action that changes the spread.
pub fn action() -> ActionLook<ToggleSpread> {
    let entry = ActionEntry::new(LABEL, ToggleSpread::default());
    let entry = entry.icon(Icon::Spread).only_in(MODELING);
    let radius = FieldLook::new("radius", "Radius").unit("m").at_least(0.0);
    let look = ActionLook::new(LABEL).field(radius).field(fade_field());
    let look = look.field(FieldLook::new("follows_edges", "Along the edges"));
    look.entry(entry.shortcut(KeyboardShortcut::new(Modifiers::NONE, KEY)))
}

pub struct SpreadToggle;

impl ToolbarPart for SpreadToggle {
    fn order(&self) -> i32 {
        50
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let name = tr(LABEL);
        let help = format!("{name} ({})", KEY.symbol_or_name());
        let around = Around::kept(ctx.session);
        let is_on = around.radius > 0.0;
        let mut change = None;
        let is_clicked = tool_with_options(ui, Icon::Spread, name, &help, is_on, |ui| {
            change = around.ui(ui);
        });
        if let Some(change) = change.or(is_clicked.then(ToggleSpread::default)) {
            ctx.commands.act(&change);
        }
    }
}

impl Around {
    /// What was kept for the next operations.
    ///
    /// # Arguments
    ///
    /// * `session` - What the editor remembers.
    fn kept(session: &mut ResourceMap) -> Self {
        let kept = kept(session, SPREAD);
        let field = |name: &str| kept.and_then(|kept| kept.get(name));
        let fade = field("fade").and_then(Value::as_str).unwrap_or_default();
        Self {
            radius: field("radius").and_then(Value::as_f64).unwrap_or(0.0),
            fade: Fade::ALL
                .into_iter()
                .find(|it| name(*it) == fade)
                .unwrap_or_default(),
            follows_edges: field("follows_edges")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }

    /// Keeps it for the next operations. The user also changes the radius with the wheel once vertices move.
    ///
    /// # Arguments
    ///
    /// * `session` - Where it is kept.
    fn keep(self, session: &mut ResourceMap) {
        let value = json!({
            "radius": self.radius,
            "follows_edges": self.follows_edges,
            "fade": name(self.fade),
        });
        keep(session, SPREAD, value);
    }

    /// The options, in their window. Returns what the user changes.
    ///
    /// # Arguments
    ///
    /// * `ui` - The window.
    fn ui(self, ui: &mut Ui) -> Option<ToggleSpread> {
        let mut change = ToggleSpread::default();
        let label = tr("Radius");
        let options = Number {
            unit: "m",
            range: 0.0..=1e6,
            ..Number::default()
        };
        let field = |ui: &mut Ui| number(ui, label, self.radius, &options);
        let radius = Property::new(label).show(ui, field).0;
        change.radius = radius.map(|edited| edited.value as f32);
        let look = fade_field();
        let names: Vec<_> = look.variants.iter().map(|(_, label)| tr(label)).collect();
        let position = |fade: &str| look.variants.iter().position(|(known, _)| *known == fade);
        let current = position(&name(self.fade)).map(|index| names[index]);
        let label = tr(look.label);
        let field = |ui: &mut Ui| choice(ui, label, current, &names);
        let chosen = Property::new(label).show(ui, field).0;
        let chosen = chosen.map(|index| look.variants[index].0);
        change.fade =
            chosen.and_then(|chosen| Fade::ALL.into_iter().find(|it| name(*it) == chosen));
        curve(ui, self.fade);
        let label = tr("Measured");
        let ways = [tr("In a straight line"), tr("Along the edges")];
        let current = ways[usize::from(self.follows_edges)];
        let field = |ui: &mut Ui| choice(ui, label, Some(current), &ways);
        let way = Property::new(label).show(ui, field).0;
        change.follows_edges = way.map(|index| index == 1);
        caption(ui, tr("The wheel changes the radius while vertices move."));
        let is_changed =
            change.radius.is_some() || change.fade.is_some() || change.follows_edges.is_some();
        is_changed.then_some(change)
    }
}

/// The name of a kind of curve, in the code.
///
/// # Arguments
///
/// * `fade` - The kind.
fn name(fade: Fade) -> String {
    format!("{fade:?}")
}

/// Draws how much vertices follow, from the selection on the left to the radius on the right.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `fade` - The kind of curve.
fn curve(ui: &mut Ui, fade: Fade) {
    const HEIGHT: f32 = 64.0;
    const MARGIN: f32 = 8.0;
    const STEPS: u8 = 48;
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), HEIGHT);
    let (area, _) = ui.allocate_exact_size(space, Sense::hover());
    ui.painter()
        .rect_filled(area, size::FIELD / 3.0, theme.field);
    let inside = area.shrink(MARGIN);
    let place = |step: u8| {
        let along = f32::from(step) / f32::from(STEPS);
        let height = fade.at(along, 1.0);
        Pos2::new(
            inside.left() + inside.width() * along,
            inside.bottom() - inside.height() * height,
        )
    };
    let line = (0..=STEPS).map(place).collect();
    let stroke = Stroke::new(2.0, theme.green_text);
    ui.painter().add(Shape::line(line, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_comes_back() {
        let mut session = ResourceMap::default();
        let first = Around::kept(&mut session);
        assert_eq!((first.radius, first.fade), (0.0, Fade::Smooth));
        let new = Around {
            radius: 2.0,
            fade: Fade::Sharp,
            follows_edges: true,
        };
        new.keep(&mut session);
        assert_eq!(Around::kept(&mut session), new);
    }

    #[test]
    fn every_curve_has_a_name() {
        let look = fade_field();
        for fade in Fade::ALL {
            let mut names = look.variants.iter();
            assert!(names.any(|(known, _)| *known == name(fade)), "{fade:?}");
        }
        assert_eq!(look.variants.len(), Fade::ALL.len());
    }
}
