use crate::add_mesh::Adding;
use crate::held_tool::{Tool, hold};
use crate::keys;
use crate::state::Modeling;
use editor_api::egui::{RichText, ScrollArea, Ui, vec2};
use editor_api::ui_kit::{Button, Icon, Theme, semibold, tool_line, tr, window_below};
use editor_api::{Panel, PanelContext};
use modeling_editor_types::menus::ADD;
use modeling_editor_types::{HeldTool, WorkOn};

/// The button that adds a mesh, and every tool that the user can hold in the view.
pub struct ToolsPanel;

impl Panel for ToolsPanel {
    fn title(&self) -> &str {
        "Tools"
    }

    fn icon(&self) -> Icon {
        Icon::Select
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let main = ctx.selection.main();
        let edited = ctx.session.get::<Modeling>();
        let edited = edited.and_then(|state| state.edited(ctx.world, main));
        let edited = edited.map(|edited| edited.object);
        let button = Button::new(tr("Add a mesh"))
            .icon(Icon::Add)
            .wide()
            .show(ui);
        let button = button.on_hover_text(keys::name(ui, ADD.shortcuts));
        let mut adding = Adding {
            world: ctx.world,
            extensions: ctx.extensions,
            session: ctx.session,
            edited,
        };
        let mut request = None;
        window_below(&button, |ui| request = adding.ui(ui));
        if let Some(request) = request {
            ctx.commands.request(request);
        }
        ui.add_space(4.0);
        let work_on = match edited {
            Some(_) => WorkOn::Mesh,
            None => WorkOn::Objects,
        };
        let mut tools = Tool::all(ctx.world, ctx.extensions, work_on);
        tools.retain(|tool| !tool.look.draws_shapes);
        let held = *ctx.session.get_or_default::<HeldTool>();
        let chosen = ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| sections(ui, &tools, held));
        if let Some(chosen) = chosen.inner {
            hold(ctx.extensions, ctx.session, chosen);
        }
    }
}

/// Shows the tools below the titles of their sections. Returns what the user holds next, if they click one.
///
/// # Arguments
///
/// * `ui` - The panel.
/// * `tools` - The tools, in order.
/// * `held` - What the user holds.
fn sections(ui: &mut Ui, tools: &[Tool], held: HeldTool) -> Option<HeldTool> {
    ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
    let mut chosen = None;
    for tools in tools.chunk_by(|a, b| a.look.section.id == b.look.section.id) {
        let title = RichText::new(tr(tools[0].look.section.label)).font(semibold(12.0));
        ui.add_space(6.0);
        ui.label(title.color(Theme::of(ui).text));
        chosen = lines(ui, tools, held).or(chosen);
    }
    chosen
}

/// Shows the tools of a section, side by side if there is room.
///
/// # Arguments
///
/// * `ui` - The panel.
/// * `tools` - The tools.
/// * `held` - What the user holds.
fn lines(ui: &mut Ui, tools: &[Tool], held: HeldTool) -> Option<HeldTool> {
    /// The width that a name needs.
    const NARROWEST: f32 = 108.0;
    let room = ui.available_width();
    let columns = ((room / NARROWEST) as usize).clamp(1, 3);
    let gap = ui.spacing().item_spacing.x;
    let width = (room - gap * (columns - 1) as f32) / columns as f32;
    let mut chosen = None;
    for tools in tools.chunks(columns) {
        ui.horizontal(|ui| {
            for tool in tools {
                let look = &tool.look;
                let name = tr(look.label);
                let help = match keys::name(ui, tool.shortcuts()) {
                    keys if keys.is_empty() => name.to_owned(),
                    keys => format!("{name} ({keys})"),
                };
                let line = tool_line(ui, look.icon, name, tool.is_held(held), width);
                if line.on_hover_text(help).clicked() {
                    chosen = Some(tool.chosen(held));
                }
            }
        });
    }
    chosen
}
