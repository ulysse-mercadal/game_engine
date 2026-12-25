//! Turns on the changes around the selection, for the operations that move vertices.

use crate::change::SPREAD;
use bevy_reflect::Reflect;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Icon, tool_toggle, tr};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, FieldLook, ToolbarPart,
};
use engine_api::ResourceMap;
use engine_api::ecs::{Component, Value};
use modeling_editor_types::{KeptSettings, MODELING};

const RADIUS: &str = "radius";
/// How far it goes at first.
const START: f64 = 1.0;
const KEY: Key = Key::O;

/// Turns on or off the changes around the selection: the operations that move vertices then also
/// move those that are close, less and less with the distance. This is not undone.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh_operations.spread")]
pub struct ToggleSpread {
    /// How far it goes, in the space of the mesh. 0 turns it off. Without it, turns it on or off.
    pub radius: Option<f32>,
}

impl Action for ToggleSpread {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let new = if is_on(ctx.session) { 0.0 } else { START };
        set_radius(ctx.session, self.radius.map_or(new, f64::from));
        Ok(())
    }
}

/// How to show the action that turns the spread on and off.
pub fn action() -> ActionLook<ToggleSpread> {
    let label = "Move around the selection too";
    let entry = ActionEntry::new(label, ToggleSpread::default());
    let entry = entry.icon(Icon::Spread).only_in(MODELING);
    let radius = FieldLook::new(RADIUS, "Radius").unit("m").at_least(0.0);
    let look = ActionLook::new(label).field(radius);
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
        let name = tr("Move around the selection too");
        let help = format!("{name} ({})", KEY.symbol_or_name());
        let button = tool_toggle(ui, Icon::Spread, name, is_on(ctx.session));
        if button.on_hover_text(help).clicked() {
            ctx.commands.act(&ToggleSpread::default());
        }
    }
}

/// How far a move reaches around the selection, or 0.
///
/// # Arguments
///
/// * `kept` - The settings that the operations share.
fn radius(kept: &KeptSettings) -> f64 {
    let spread = kept.0.get(SPREAD);
    let radius = spread.and_then(|spread| spread.get(RADIUS)?.as_f64());
    radius.unwrap_or(0.0)
}

/// Whether a move also moves what is around the selection.
///
/// # Arguments
///
/// * `session` - What the editor remembers.
fn is_on(session: &mut ResourceMap) -> bool {
    radius(session.get_or_default::<KeptSettings>()) > 0.0
}

/// Keeps how far the next operations go. The user changes it with the wheel once vertices move.
///
/// # Arguments
///
/// * `session` - Where it is kept.
/// * `radius` - How far, or 0 to only move the selection.
fn set_radius(session: &mut ResourceMap, radius: f64) {
    let kept = session.get_or_default::<KeptSettings>();
    let spread = kept.0.entry(SPREAD.to_owned());
    let spread = spread.or_insert_with(|| Value::Object(Default::default()));
    if let Some(spread) = spread.as_object_mut() {
        spread.insert(RADIUS.to_owned(), radius.into());
        let follows_edges = spread.entry("follows_edges");
        follows_edges.or_insert(false.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_turned_on_and_off_without_losing_the_rest() {
        let mut session = ResourceMap::default();
        assert!(!is_on(&mut session));
        set_radius(&mut session, START);
        assert!(is_on(&mut session));
        let kept = session.get_or_default::<KeptSettings>();
        let spread = kept.0.get_mut(SPREAD).unwrap();
        spread["follows_edges"] = true.into();
        set_radius(&mut session, 0.0);
        assert!(!is_on(&mut session));
        let kept = session.get_or_default::<KeptSettings>();
        assert_eq!(kept.0[SPREAD]["follows_edges"], true);
    }
}
