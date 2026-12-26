use crate::WORKSPACE;
use crate::settings::{Held, SculptSettings};
use editor_api::egui::{Ui, vec2};
use editor_api::ui_kit::{Icon, segments, semibold, size, text_width, tool_line, tool_toggle, tr};
use editor_api::{ActionContext, ToolbarPart};
use sculpt_editor_types::{AreaShape, AreaTool, area_tools};

/// The room of each shape.
const SHAPE_WIDTH: f32 = 64.0;

/// The room around the name of a tool, with its icon.
const AROUND_NAME: f32 = 44.0;

/// The brush, the tools that work on a part of the view, and the filters of the shape.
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
        let settings = ctx.session.get_or_default::<SculptSettings>();
        let brush = tr("Brush");
        let button = tool_toggle(ui, Icon::Brush, brush, settings.held == Held::Brush);
        if button.on_hover_text(brush).clicked() {
            settings.held = Held::Brush;
        }
        if !tools.is_empty() {
            area_buttons(ui, &tools, settings.held_area(ctx.extensions), settings);
        }
        if let Some(filter) = settings.filter.kind(ctx.extensions) {
            let is_held = settings.held == Held::Filter;
            if named(ui, Icon::Filter, tr("Filter"), is_held, tr(filter.help)) {
                settings.held = if is_held { Held::Brush } else { Held::Filter };
            }
        }
    }
}

/// The tools that work on a part of the view, after what the user can draw for them.
///
/// # Arguments
///
/// * `ui` - The toolbar.
/// * `tools` - The tools.
/// * `held` - The one that the user holds.
/// * `settings` - What they chose.
fn area_buttons(
    ui: &mut Ui,
    tools: &[AreaTool],
    held: Option<AreaTool>,
    settings: &mut SculptSettings,
) {
    let shapes = held.map_or(&AreaShape::ALL[..], |tool| tool.shapes);
    let shape = settings.area.shape;
    let shape = held.map_or(shape, |tool| tool.shape(shape));
    let names: Vec<_> = shapes.iter().map(|shape| shape_name(*shape)).collect();
    let current = shapes.iter().position(|it| *it == shape).unwrap_or(0);
    let room = vec2(SHAPE_WIDTH * shapes.len() as f32, size::FIELD);
    let chosen = ui.allocate_ui(room, |ui| segments(ui, tr("Outline"), current, &names));
    if let Some(chosen) = chosen.inner {
        settings.area.shape = shapes[chosen];
    }
    for tool in tools {
        let is_held = held.is_some_and(|held| held.id == tool.id);
        let help = match tool.key {
            Some(key) => format!("{} ({})", tr(tool.help), key.symbol_or_name()),
            None => tr(tool.help).to_owned(),
        };
        if named(ui, tool.icon, tr(tool.label), is_held, &help) {
            settings.held = match is_held {
                true => Held::Brush,
                false => Held::Area(tool.id.to_owned()),
            };
        }
    }
}

/// A button with an icon and a name. Returns whether the user clicks on it.
///
/// # Arguments
///
/// * `ui` - The toolbar.
/// * `icon` - The icon.
/// * `name` - The name.
/// * `is_on` - Whether the user holds this tool.
/// * `help` - What it does.
fn named(ui: &mut Ui, icon: Icon, name: &str, is_on: bool, help: &str) -> bool {
    let width = text_width(ui, name, semibold(12.0)) + AROUND_NAME;
    let button = tool_line(ui, icon, name, is_on, width);
    button.on_hover_text(help).clicked()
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
