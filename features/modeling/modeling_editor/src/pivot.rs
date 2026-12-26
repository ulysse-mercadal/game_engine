//! The choice of the point and of the axes that things turn and grow around.

use bevy_reflect::Reflect;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, tool_choice, tr};
use editor_api::{Action, ActionContext, ActionError, ActionLook, FieldLook, ToolbarPart};
use engine_api::ecs::Component;
use modeling_editor_types::{MODELING, Pivot};
use scene_editor_types::ToolSettings;

/// The names of the points, in the code and for the user.
const POINTS: [(&str, &str); 4] = [
    ("Middle", "Middle"),
    ("Box", "Center of the box"),
    ("Cursor", "3D cursor"),
    ("Active", "Active element"),
];
const AXES: [&str; 2] = ["World", "Local"];

/// Chooses the point that things turn and grow around in the modeling workspace, and the axes that the
/// handles and the keys X, Y and Z follow. This is not undone.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "modeling.pivot")]
pub struct ChoosePivot {
    /// The point, or none to keep it.
    pub point: Option<Pivot>,
    /// Whether the axes are those of the object instead of those of the world, or none to keep them.
    pub is_local: Option<bool>,
}

impl Action for ChoosePivot {
    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        if let Some(point) = self.point {
            ctx.session.insert(point);
        }
        let settings = ctx.session.get_or_default::<ToolSettings>();
        settings.is_local = self.is_local.unwrap_or(settings.is_local);
        Ok(())
    }
}

/// How to show the action that chooses the pivot.
pub fn action() -> ActionLook<ChoosePivot> {
    ActionLook::new("Pivot point")
        .field(FieldLook::new("point", "Pivot point").variants(&POINTS))
        .field(FieldLook::new("is_local", "Local"))
}

pub struct PivotChoice;

impl ToolbarPart for PivotChoice {
    fn order(&self) -> i32 {
        47
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let is_local = ctx.session.get_or_default::<ToolSettings>().is_local;
        let names = AXES.map(tr);
        let label = tr("Axes of the tools");
        let current = names[usize::from(is_local)];
        let axes = tool_choice(ui, Icon::World, label, current, &names);
        let pivot = *ctx.session.get_or_default::<Pivot>();
        let names = POINTS.map(|(_, name)| tr(name));
        let label = tr("Pivot point");
        let point = tool_choice(ui, Icon::Pivot, label, names[pivot as usize], &names);
        if axes.is_some() || point.is_some() {
            ctx.commands.act(&ChoosePivot {
                point: point.map(|index| Pivot::ALL[index]),
                is_local: axes.map(|index| index == 1),
            });
        }
    }
}
