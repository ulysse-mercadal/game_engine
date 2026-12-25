use crate::WORKSPACE;
use crate::settings::PaintSettings;
use editor_api::egui::Ui;
use editor_api::ui_kit::{tool_toggle, tr};
use editor_api::{ActionContext, ToolbarPart};
use paint_editor_types::brushes;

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
        let settings = ctx.session.get_or_default::<PaintSettings>();
        let current = settings.kind(ctx.extensions).map(|kind| kind.id);
        for brush in brushes(ctx.extensions) {
            let label = tr(brush.label);
            let is_current = current == Some(brush.id);
            let button = tool_toggle(ui, brush.icon, label, is_current);
            if button.on_hover_text(label).clicked() {
                settings.brush = brush.id.to_owned();
            }
        }
    }
}
