//! Turns on the merge of what is moved with what is there.

use crate::change::MERGE_CLOSER_THAN;
use crate::kept::{check_length, keep, kept};
use bevy_reflect::Reflect;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, Number, Property, caption, number, tool_with_options, tr};
use editor_api::{
    Action, ActionContext, ActionEntry, ActionError, ActionLook, FieldLook, ToolbarPart,
};
use engine_api::ResourceMap;
use engine_api::ecs::{Component, Resource, Value};
use modeling_editor_types::MODELING;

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

/// How close it was before it was turned off.
#[derive(Resource)]
#[resource(id = "mesh_operations.last_merge_distance")]
struct LastDistance(f64);

impl Default for LastDistance {
    fn default() -> Self {
        Self(START)
    }
}

impl Action for ToggleAutoMerge {
    fn check(&self, _: &ActionContext) -> Result<(), ActionError> {
        check_length(self.distance)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let old = distance(ctx.session);
        let last = ctx.session.get_or_default::<LastDistance>();
        if old > 0.0 {
            last.0 = old;
        }
        let new = if old > 0.0 { 0.0 } else { last.0 };
        let distance = self.distance.map_or(new, f64::from);
        keep(ctx.session, MERGE_CLOSER_THAN, distance);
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
        let (name, old) = (tr(LABEL), distance(ctx.session));
        let mut new = None;
        let is_clicked = tool_with_options(ui, Icon::Merge, name, name, old > 0.0, |ui| {
            let label = tr("Distance");
            let options = Number {
                unit: "m",
                decimals: 4,
                speed: 0.0005,
                range: 0.0..=1.0,
                ..Number::default()
            };
            let field = |ui: &mut Ui| number(ui, label, old, &options);
            let edited = Property::new(label).show(ui, field).0;
            new = edited.map(|edited| edited.value as f32);
            caption(
                ui,
                tr("Vertices that end closer than this to another one become one with it."),
            );
        });
        if is_clicked || new.is_some() {
            ctx.commands.act(&ToggleAutoMerge { distance: new });
        }
    }
}

/// How close vertices have to be for the next operations to merge them, or 0 if they do not.
///
/// # Arguments
///
/// * `session` - What the editor remembers.
fn distance(session: &mut ResourceMap) -> f64 {
    let distance = kept(session, MERGE_CLOSER_THAN).and_then(Value::as_f64);
    distance.unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use modeling_editor_types::KeptSettings;

    #[test]
    fn the_next_moves_merge_while_it_is_on() {
        let mut session = ResourceMap::default();
        assert_eq!(distance(&mut session), 0.0);
        keep(&mut session, MERGE_CLOSER_THAN, START);
        assert_eq!(distance(&mut session), START);
        let mut settings = Value::Object(Default::default());
        settings[MERGE_CLOSER_THAN] = 0.0.into();
        let kept = session.get_or_default::<KeptSettings>();
        kept.fill(&mut settings, &[MERGE_CLOSER_THAN]);
        assert_eq!(settings[MERGE_CLOSER_THAN], START);
    }
}
