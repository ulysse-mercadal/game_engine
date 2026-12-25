//! Turns on the changes around the selection, for the operations that move vertices.

use crate::change::SPREAD;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Icon, tool_toggle, tr};
use editor_api::{Action, ActionContext, ToolbarPart};
use engine_api::ResourceMap;
use engine_api::ecs::Value;
use modeling_editor_types::{KeptSettings, MODELING};

const RADIUS: &str = "radius";
const KEY: Key = Key::O;

pub fn action() -> Action {
    Action {
        id: "mesh_operations.spread",
        label: "Move around the selection too",
        icon: Some(Icon::Spread),
        shortcut: Some(KeyboardShortcut::new(Modifiers::NONE, KEY)),
        workspace: Some(MODELING),
        is_enabled: |_| true,
        run: |ctx| toggle(ctx.session),
    }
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
            toggle(ctx.session);
        }
    }
}

fn radius(kept: &KeptSettings) -> f64 {
    let spread = kept.0.get(SPREAD);
    let radius = spread.and_then(|spread| spread.get(RADIUS)?.as_f64());
    radius.unwrap_or(0.0)
}

fn is_on(session: &mut ResourceMap) -> bool {
    radius(session.get_or_default::<KeptSettings>()) > 0.0
}

/// The user chooses the size with the wheel once vertices move.
fn toggle(session: &mut ResourceMap) {
    const START: f64 = 1.0;
    let kept = session.get_or_default::<KeptSettings>();
    let new = if radius(kept) > 0.0 { 0.0 } else { START };
    let spread = kept.0.entry(SPREAD.to_owned());
    let spread = spread.or_insert_with(|| Value::Object(Default::default()));
    if let Some(spread) = spread.as_object_mut() {
        spread.insert(RADIUS.to_owned(), new.into());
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
        toggle(&mut session);
        assert!(is_on(&mut session));
        let kept = session.get_or_default::<KeptSettings>();
        let spread = kept.0.get_mut(SPREAD).unwrap();
        spread["follows_edges"] = true.into();
        toggle(&mut session);
        assert!(!is_on(&mut session));
        let kept = session.get_or_default::<KeptSettings>();
        assert_eq!(kept.0[SPREAD]["follows_edges"], true);
    }
}
