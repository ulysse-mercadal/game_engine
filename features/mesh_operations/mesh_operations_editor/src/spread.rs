//! Turns on the changes around the selection, for the operations that move vertices.

use crate::change::SPREAD;
use crate::kept::{check_length, keep, kept};
use bevy_reflect::Reflect;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Entry, Icon, Number, ToolPicker, number, tr};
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
            false => tr("No").to_owned(),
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

    /// The entries of its menu. Returns what the user changes.
    ///
    /// # Arguments
    ///
    /// * `ui` - The menu.
    fn ui(self, ui: &mut Ui) -> Option<ToggleSpread> {
        let is_on = self.radius > 0.0;
        let entry = Entry::new(tr("Take what is around too")).icon(Icon::Influence);
        if entry.toggle(is_on).show(ui).clicked() {
            return Some(ToggleSpread::default());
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
        let radius = Entry::new(label).show_field(ui, field);
        change.radius = radius.map(|edited| edited.value as f32);
        let curves = Entry::new(tr("Falloff")).icon(icon(self.fade));
        curves.show_menu(ui, |ui| change.fade = self.curves(ui));
        let entry = Entry::new(tr("Only what is connected")).icon(Icon::Link);
        let is_clicked = entry.toggle(self.follows_edges).show(ui).clicked();
        change.follows_edges = is_clicked.then_some(!self.follows_edges);
        let is_changed =
            change.radius.is_some() || change.fade.is_some() || change.follows_edges.is_some();
        is_changed.then_some(change)
    }

    /// The kinds of curves. Returns the one that the user clicks.
    ///
    /// # Arguments
    ///
    /// * `ui` - The menu.
    fn curves(self, ui: &mut Ui) -> Option<Fade> {
        let look = fade_field();
        let mut chosen = None;
        for fade in Fade::ALL {
            let code = name(fade);
            let entry = Entry::new(look.variant_label(&code)).icon(icon(fade));
            if entry.checked(fade == self.fade).show(ui).clicked() {
                chosen = Some(fade);
            }
        }
        chosen
    }
}

/// The picture of a kind of curve.
///
/// # Arguments
///
/// * `fade` - The kind.
fn icon(fade: Fade) -> Icon {
    match fade {
        Fade::Smooth => Icon::FadeSmooth,
        Fade::Round => Icon::FadeRound,
        Fade::Linear => Icon::FadeLinear,
        Fade::Sharp => Icon::FadeSharp,
        Fade::Root => Icon::FadeRoot,
        Fade::InverseSquare => Icon::FadeInverseSquare,
        Fade::Constant => Icon::FadeConstant,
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
