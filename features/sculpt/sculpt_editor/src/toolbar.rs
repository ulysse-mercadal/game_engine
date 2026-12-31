use crate::WORKSPACE;
use crate::filter_settings::Filtered;
use crate::settings::{Held, SculptSettings};
use crate::transform_view::TransformTool;
use editor_api::egui::{Response, Ui, vec2};
use editor_api::ui_kit::{Icon, ToolLine, segments, size, tool_toggle, tr};
use editor_api::{ActionContext, ToolbarPart};
use sculpt_editor_types::{AreaShape, AreaTool, area_tools};

/// The room of each shape.
const SHAPE_WIDTH: f32 = 59.0;

/// The room of a button without a name, with what is between two of them.
const ICON_WIDTH: f32 = 38.0;

/// The name of the tool that grows from a place.
const SPREAD: &str = "Spread over";

/// The brush, the tools that work on a part of the view, and the filters.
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
        let current = |filtered| settings.filter(filtered).kind(ctx.extensions);
        let filters = Filtered::ALL.map(|filtered| (filtered, current(filtered)));
        let filters = filters
            .into_iter()
            .filter_map(|(filtered, kind)| Some((filtered, kind?)));
        let filters: Vec<_> = filters.collect();
        let names = tools.iter().map(|tool| tool.label);
        let names = names.chain(filters.iter().map(|(filtered, _)| filtered.label()));
        let spread = settings.spread.kind(ctx.extensions);
        let names = names.chain(spread.map(|_| SPREAD));
        let has_names = has_room(ui, names.map(tr));
        let brush = tr("Brush");
        let button = tool_toggle(ui, Icon::Brush, brush, settings.held == Held::Brush);
        if button.on_hover_text(brush).clicked() {
            settings.held = Held::Brush;
        }
        if !tools.is_empty() {
            area_buttons(
                ui,
                &tools,
                settings.held_area(ctx.extensions),
                settings,
                has_names,
            );
        }
        for (filtered, kind) in filters {
            let this = Held::Filter(filtered);
            let is_held = settings.held == this;
            let name = tr(filtered.label());
            let button = tool_button(ui, filtered.icon(), name, is_held, has_names);
            if button.on_hover_text(tr(kind.help)).clicked() {
                settings.held = if is_held { Held::Brush } else { this };
            }
        }
        if let Some(spread) = spread {
            let is_held = settings.held == Held::Spread;
            let name = tr(SPREAD);
            let button = tool_button(ui, Icon::Spread, name, is_held, has_names);
            if button.on_hover_text(tr(spread.help)).clicked() {
                settings.held = if is_held { Held::Brush } else { Held::Spread };
            }
        }
        for tool in TransformTool::ALL {
            let (name, this) = (tr(tool.label()), Held::Transform(tool));
            let is_held = settings.held == this;
            let button = tool_toggle(ui, tool.icon(), name, is_held);
            if button.on_hover_text(name).clicked() {
                settings.held = if is_held { Held::Brush } else { this };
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
/// * `has_names` - Whether there is room for the names.
fn area_buttons(
    ui: &mut Ui,
    tools: &[AreaTool],
    held: Option<AreaTool>,
    settings: &mut SculptSettings,
    has_names: bool,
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
        let button = tool_button(ui, tool.icon, tr(tool.label), is_held, has_names);
        if button.on_hover_text(help).clicked() {
            settings.held = match is_held {
                true => Held::Brush,
                false => Held::Area(tool.id.to_owned()),
            };
        }
    }
}

/// Whether all the tools fit in the toolbar with their names.
///
/// # Arguments
///
/// * `ui` - The toolbar.
/// * `names` - The names.
fn has_room(ui: &Ui, names: impl Iterator<Item = &'static str>) -> bool {
    let named = names.map(|name| name_width(ui, name) + ui.spacing().item_spacing.x);
    let shapes = SHAPE_WIDTH * AreaShape::ALL.len() as f32;
    let icons = ICON_WIDTH * (TransformTool::ALL.len() + 1) as f32;
    let start = ui.cursor().left() - ui.min_rect().left();
    start + shapes + icons + named.sum::<f32>() <= ui.clip_rect().width()
}

/// The room of a button with its name, whatever its icon is.
///
/// # Arguments
///
/// * `ui` - The toolbar.
/// * `name` - The name.
fn name_width(ui: &Ui, name: &str) -> f32 {
    ToolLine::new(Icon::Brush, name).width(ui)
}

/// A button with an icon, and with a name if there is room.
///
/// # Arguments
///
/// * `ui` - The toolbar.
/// * `icon` - The icon.
/// * `name` - The name.
/// * `is_on` - Whether the user holds this tool.
/// * `has_name` - Whether there is room.
fn tool_button(ui: &mut Ui, icon: Icon, name: &str, is_on: bool, has_name: bool) -> Response {
    if !has_name {
        return tool_toggle(ui, icon, name, is_on);
    }
    let width = name_width(ui, name);
    ToolLine::new(icon, name).on(is_on).show(ui, width)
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

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::{Context, RawInput};
    use editor_api::ui_kit::install;

    #[test]
    fn the_name_of_a_tool_is_whole() {
        let ctx = Context::default();
        install(&ctx);
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            for name in [SPREAD, "Mask", "Smooth"] {
                let needed = ToolLine::new(Icon::Spread, name).width(ui);
                let width = tool_button(ui, Icon::Spread, name, true, true).rect.width();
                assert!(width >= needed, "{name}: {width} instead of {needed}");
            }
        });
        output.textures_delta.clear();
    }
}
