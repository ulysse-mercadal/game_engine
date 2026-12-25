//! Turns on the merge of what is moved with what is there.

use crate::change::MERGE_CLOSER_THAN;
use bevy_reflect::Reflect;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, tool_toggle, tr};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, FieldLook, ToolbarPart,
};
use engine_api::ResourceMap;
use engine_api::ecs::Component;
use modeling_editor_types::{KeptSettings, MODELING};

const LABEL: &str = "Merge automatically";
/// How close vertices have to be when it is turned on, in meters.
const START: f64 = 0.001;

/// Turns on or off the automatic merge: vertices that are moved, turned or resized onto another one
/// then become one with it. This is not undone.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "mesh_operations.auto_merge")]
pub struct ToggleAutoMerge {
    /// How close vertices have to be, in the space of the mesh. 0 turns it off. Without it, turns
    /// it on or off.
    pub distance: Option<f32>,
}

impl Action for ToggleAutoMerge {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let new = if is_on(ctx.session) { 0.0 } else { START };
        let distance = self.distance.map_or(new, f64::from);
        set_distance(ctx.session, distance);
        Ok(())
    }
}

/// How to show the action that turns the automatic merge on and off.
pub fn action() -> ActionLook<ToggleAutoMerge> {
    let entry = ActionEntry::new(LABEL, ToggleAutoMerge::default());
    let distance = FieldLook::new("distance", "Merge closer than").unit("m");
    let look = ActionLook::new(LABEL).field(distance.limits(0.0, 1.0).decimals(4));
    look.entry(entry.icon(Icon::Merge).only_in(MODELING))
}

pub struct AutoMergeToggle;

impl ToolbarPart for AutoMergeToggle {
    fn order(&self) -> i32 {
        51
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let button = tool_toggle(ui, Icon::Merge, tr(LABEL), is_on(ctx.session));
        if button.on_hover_text(tr(LABEL)).clicked() {
            ctx.commands.act(&ToggleAutoMerge::default());
        }
    }
}

/// Whether vertices merge when they are moved.
///
/// # Arguments
///
/// * `session` - What the editor remembers.
fn is_on(session: &mut ResourceMap) -> bool {
    let kept = session.get_or_default::<KeptSettings>();
    let distance = kept.0.get(MERGE_CLOSER_THAN);
    distance
        .and_then(|distance| distance.as_f64())
        .unwrap_or(0.0)
        > 0.0
}

/// Keeps how close vertices have to be for the next operations to merge them.
///
/// # Arguments
///
/// * `session` - Where it is kept.
/// * `distance` - How close, or 0 to never merge.
fn set_distance(session: &mut ResourceMap, distance: f64) {
    let kept = session.get_or_default::<KeptSettings>();
    kept.0.insert(MERGE_CLOSER_THAN.to_owned(), distance.into());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::Value;

    #[test]
    fn the_next_moves_merge_while_it_is_on() {
        let mut session = ResourceMap::default();
        assert!(!is_on(&mut session));
        set_distance(&mut session, START);
        assert!(is_on(&mut session));
        let mut settings = Value::Object(Default::default());
        settings[MERGE_CLOSER_THAN] = 0.0.into();
        let kept = session.get_or_default::<KeptSettings>();
        kept.fill(&mut settings, &[MERGE_CLOSER_THAN]);
        assert_eq!(settings[MERGE_CLOSER_THAN], START);
        set_distance(&mut session, 0.0);
        assert!(!is_on(&mut session));
    }
}
