use crate::WORKSPACE;
use crate::settings::SculptSettings;
use editor_api::egui::{Ui, vec2};
use editor_api::ui_kit::{Icon, segments, semibold, size, text_width, tool_line, tool_toggle, tr};
use editor_api::{ActionContext, ToolbarPart};
use sculpt_editor_types::{AreaShape, area_tools};

/// The room of each shape.
const SHAPE_WIDTH: f32 = 64.0;

/// The room around the name of a tool, with its icon.
const AROUND_NAME: f32 = 44.0;

/// The brush, then the tools that work on a part of the view.
pub struct SculptButtons;

impl ToolbarPart for SculptButtons {
    fn order(&self) -> i32 {
        0
    }

    fn workspace(&self) -> Option<&str> {
        Some(WORKSPACE)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let tools = area_tools(ctx.extensions);
        let settings = &mut ctx.session.get_or_default::<SculptSettings>().area;
        let held = settings.held(ctx.extensions);
        let brush = tr("Brush");
        let button = tool_toggle(ui, Icon::Brush, brush, held.is_none());
        if button.on_hover_text(brush).clicked() {
            settings.tool = None;
        }
        if tools.is_empty() {
            return;
        }
        let shapes = held.map_or(&AreaShape::ALL[..], |tool| tool.shapes);
        let shape = held.map_or(settings.shape, |tool| tool.shape(settings.shape));
        let names: Vec<_> = shapes.iter().map(|shape| shape_name(*shape)).collect();
        let current = shapes.iter().position(|it| *it == shape).unwrap_or(0);
        let room = vec2(SHAPE_WIDTH * shapes.len() as f32, size::FIELD);
        let chosen = ui.allocate_ui(room, |ui| segments(ui, tr("Outline"), current, &names));
        if let Some(chosen) = chosen.inner {
            settings.shape = shapes[chosen];
        }
        for tool in &tools {
            let is_held = held.is_some_and(|held| held.id == tool.id);
            let name = tr(tool.label);
            let width = text_width(ui, name, semibold(12.0)) + AROUND_NAME;
            let button = tool_line(ui, tool.icon, name, is_held, width);
            let help = match tool.key {
                Some(key) => format!("{} ({})", tr(tool.help), key.symbol_or_name()),
                None => tr(tool.help).to_owned(),
            };
            if button.on_hover_text(help).clicked() {
                settings.tool = (!is_held).then(|| tool.id.to_owned());
            }
        }
    }
}

/// What the user reads for a shape.
///
/// # Arguments
///
/// * `shape` - The shape.
fn shape_name(shape: AreaShape) -> &'static str {
    match shape {
        AreaShape::Box => tr("Box"),
        AreaShape::Lasso => tr("Lasso"),
        AreaShape::Line => tr("Line"),
        AreaShape::Polygon => tr("Polygon"),
    }
}
