//! Turns on the changes around the selection, for the operations that move vertices.

use crate::change::SPREAD;
use crate::kept::{check_length, keep, kept};
use bevy_reflect::Reflect;
use editor_api::egui::{
    Align2, FontId, Key, KeyboardShortcut, Modifiers, Pos2, Response, Role, Sense, Shape, Stroke,
    Ui, WidgetInfo, vec2,
};
use editor_api::ui_kit::{
    ChoiceMark, Drawing, Entry, Icon, Number, Property, Theme, ToolPicker, check_line, line_text,
    number, picture_choice, size, tr,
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
        49
    }

    fn follows_others(&self) -> bool {
        true
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let around = Around::kept(ctx.session);
        let is_on = around.radius > 0.0;
        let value = match is_on {
            true => format!("{:.2} m", around.radius),
            false => String::new(),
        };
        let picker = ToolPicker {
            icon: Some(Icon::Influence),
            name: tr("Influence"),
            value: &value,
            is_on,
            title: tr("Take what is around too"),
            keys: KEY.symbol_or_name(),
        };
        let mut change = None;
        picker.show(ui, |ui| change = around.ui(ui));
        if let Some(change) = change {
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
        let is_on = self.radius > 0.0;
        let choices = [
            ("No", "Only what you selected moves"),
            (
                "Yes",
                "What is around follows, less and less with the distance",
            ),
        ];
        for (index, (name, help)) in choices.into_iter().enumerate() {
            let is_chosen = is_on == (index == 1);
            let picture = |drawing: &Drawing| hill(drawing, index == 1);
            let line = picture_choice(ui, tr(name), tr(help), is_chosen, ChoiceMark::Only, picture);
            if line.clicked() && !is_chosen {
                return Some(ToggleSpread::default());
            }
        }
        if !is_on {
            return None;
        }
        Entry::separator(ui);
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
        change.fade = curves(ui, self.fade);
        let name = tr("Only what is connected");
        let is_clicked = check_line(ui, name, self.follows_edges);
        change.follows_edges = is_clicked.then_some(!self.follows_edges);
        let is_changed =
            change.radius.is_some() || change.fade.is_some() || change.follows_edges.is_some();
        is_changed.then_some(change)
    }
}

/// Shows points that go up, alone or with what is around them.
///
/// # Arguments
///
/// * `drawing` - The picture.
/// * `spreads` - Whether what is around follows.
fn hill(drawing: &Drawing, spreads: bool) {
    const MIDDLE: i8 = 4;
    for index in 0..=2 * MIDDLE {
        let away = f32::from(index - MIDDLE);
        let height = match (spreads, index == MIDDLE) {
            (_, true) => 1.0,
            (true, false) => (-away * away / 4.0).exp(),
            (false, false) => 0.0,
        };
        let place = [4.0 + f32::from(index) * 4.5, 34.0 - 22.0 * height];
        match index == MIDDLE {
            true => drawing.dot(place, 3.2, Drawing::MARK),
            false => drawing.dot(place, 1.9, drawing.theme.secondary),
        }
    }
}

/// The kinds of curves, each with its picture. Returns the one that the user clicks.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `current` - The one that is chosen.
fn curves(ui: &mut Ui, current: Fade) -> Option<Fade> {
    const COLUMNS: usize = 4;
    const GAP: f32 = 4.0;
    let look = fade_field();
    let width = (ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    let mut chosen = None;
    ui.spacing_mut().item_spacing = vec2(GAP, GAP);
    for line in Fade::ALL.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            for fade in line {
                let code = name(*fade);
                let label = look.variant_label(&code);
                if curve(ui, *fade, label, *fade == current, width).clicked() {
                    chosen = Some(*fade);
                }
            }
        });
    }
    chosen
}

/// The name of a kind of curve, in the code.
///
/// # Arguments
///
/// * `fade` - The kind.
fn name(fade: Fade) -> String {
    format!("{fade:?}")
}

/// A button that shows how much vertices follow, from the selection on the left to the radius on the right.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `fade` - The kind of curve.
/// * `label` - Its name, in the language of the user.
/// * `is_on` - Whether it is chosen.
/// * `width` - The width of the button.
fn curve(ui: &mut Ui, fade: Fade, label: &str, is_on: bool, width: f32) -> Response {
    const HEIGHT: f32 = 46.0;
    const MARGIN: f32 = 9.0;
    const BELOW: f32 = 20.0;
    const STEPS: u8 = 24;
    let theme = Theme::of(ui);
    let (area, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_on, label));
    let fill = if response.hovered() {
        theme.hover
    } else {
        theme.button
    };
    ui.painter().rect_filled(area, size::FIELD / 3.0, fill);
    let ink = match is_on {
        true => theme.green_text,
        false => theme.secondary,
    };
    let inside = area
        .shrink(MARGIN)
        .with_max_y(area.bottom() - BELOW)
        .with_min_y(area.top() + MARGIN / 2.0);
    let place = |step: u8| {
        let along = f32::from(step) / f32::from(STEPS);
        let height = fade.at(along, 1.0);
        Pos2::new(
            inside.left() + inside.width() * along,
            inside.bottom() - inside.height() * height,
        )
    };
    let line = (0..=STEPS).map(place).collect();
    ui.painter().add(Shape::line(line, Stroke::new(1.6, ink)));
    let below = area.with_min_y(area.bottom() - BELOW);
    let font = FontId::proportional(10.5);
    let shown = line_text(ui, below, label, font, ink, Align2::CENTER_CENTER);
    match shown.is_cut {
        true => response.on_hover_text(label),
        false => response,
    }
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
