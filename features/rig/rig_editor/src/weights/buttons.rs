use super::WORKSPACE;
use super::settings::WeightSettings;
use editor_api::egui::Ui;
use editor_api::ui_kit::{tool_toggle, tr};
use editor_api::{ActionContext, ToolbarPart};
use rig_editor_types::weight_brushes;

/// One button for each brush.
pub struct BrushButtons;

impl ToolbarPart for BrushButtons {
    fn order(&self) -> i32 {
        0
    }

    fn workspace(&self) -> Option<&str> {
        Some(WORKSPACE)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let settings = ctx.session.get_or_default::<WeightSettings>();
        let current = settings.kind(ctx.extensions).map(|kind| kind.id);
        for brush in weight_brushes(ctx.extensions) {
            let label = tr(brush.label);
            let button = tool_toggle(ui, brush.icon, label, current == Some(brush.id));
            if button.on_hover_text(label).clicked() {
                settings.brush = brush.id.to_owned();
            }
        }
    }
}
