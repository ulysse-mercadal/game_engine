use crate::add_mesh::add_window;
use crate::held_tool::{Tool, take};
use crate::keys;
use crate::lesson::LessonCard;
use crate::lesson_example::Example;
use crate::state::Modeling;
use editor_api::egui::{Popup, Response, RichText, ScrollArea, Sense, Ui, vec2};
use editor_api::ui_kit::{
    Button, Icon, Theme, ToolLine, close_flyout, flyout, flyout_beside, flyout_card, tr,
};
use editor_api::{Panel, PanelContext};
use engine_api::ecs::Resource;
use modeling_editor_types::menus::ADD;
use modeling_editor_types::{HeldTool, ToolChoices, ToolFamily, WorkOn};
use std::collections::HashMap;

/// Between the title of a section and what is above it.
const ABOVE_TITLE: f32 = 7.0;

/// The button that adds a mesh, and every tool that the user can hold in the view.
pub struct ToolsPanel {
    lessons: LessonCard,
}

/// The last tool that the user held in each family. It is in the session.
#[derive(Resource, Default)]
#[resource(id = "modeling_editor.last_of_families")]
struct LastOfFamilies(HashMap<&'static str, &'static str>);

/// Something that the user can take behind a line: a tool, or a way to use it.
struct Variant<'a> {
    tool: &'a Tool,
    way: Option<Way>,
}

#[derive(Clone, Copy)]
struct Way {
    label: &'static str,
    icon: Option<Icon>,
}

impl ToolsPanel {
    /// The panel, with what draws the examples of the tools.
    ///
    /// # Arguments
    ///
    /// * `lessons` - What draws them.
    pub fn new(lessons: LessonCard) -> Self {
        Self { lessons }
    }
}

impl Panel for ToolsPanel {
    fn title(&self) -> &str {
        "Tools"
    }

    fn icon(&self) -> Icon {
        Icon::Select
    }

    fn can_be_narrow(&self) -> bool {
        true
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let main = ctx.selection.main();
        let edited = ctx.session.get::<Modeling>();
        let edited = edited.and_then(|state| state.edited(ctx.world, main));
        let edited = edited.map(|edited| edited.object);
        let keys = keys::name(ui, ADD.shortcuts);
        let button = Button::new(tr("Add")).icon(Icon::Add).keys(&keys).wide();
        if button.show(ui).clicked() {
            Popup::toggle_id(ui.ctx(), add_window());
        }
        let work_on = match edited {
            Some(_) => WorkOn::Mesh,
            None => WorkOn::Objects,
        };
        let tools = Tool::all(ctx.world, ctx.extensions, work_on);
        let held = *ctx.session.get_or_default::<HeldTool>();
        if let Some(tool) = tools.iter().find(|tool| tool.is_held(held)) {
            let last = ctx.session.get_or_default::<LastOfFamilies>();
            let family = tool.look.family.map(|family| family.id);
            family.and_then(|family| last.0.insert(family, tool.look.id));
        }
        ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| self.sections(ui, ctx, &tools, held));
    }
}

impl ToolsPanel {
    /// Shows the tools below the titles of their sections, with a line for each family.
    ///
    /// # Arguments
    ///
    /// * `ui` - The panel.
    /// * `ctx` - What the panel can read and change.
    /// * `tools` - The tools, in order.
    /// * `held` - What the user holds.
    fn sections(&self, ui: &mut Ui, ctx: &mut PanelContext, tools: &[Tool], held: HeldTool) {
        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
        for tools in tools.chunk_by(|a, b| a.look.section.id == b.look.section.id) {
            section_title(ui, tr(tools[0].look.section.label));
            let same = |a: &Tool, b: &Tool| {
                let family = |tool: &Tool| tool.look.family.map(|family| family.id);
                family(a).is_some() && family(a) == family(b)
            };
            for tools in tools.chunk_by(same) {
                self.line(ui, ctx, tools, held);
            }
        }
    }

    /// Shows a line for tools of the same family, or for a single one.
    ///
    /// # Arguments
    ///
    /// * `ui` - The panel.
    /// * `ctx` - What the panel can read and change.
    /// * `tools` - The tools. There is at least one.
    /// * `held` - What the user holds.
    fn line(&self, ui: &mut Ui, ctx: &mut PanelContext, tools: &[Tool], held: HeldTool) {
        let selects = ctx.session.get_or_default::<Modeling>().selects;
        let variants: Vec<_> = tools
            .iter()
            .flat_map(|tool| Variant::of(tool, tool.ways(selects)))
            .collect();
        let now = tools.iter().find(|tool| tool.is_held(held));
        let last = ctx.session.get_or_default::<LastOfFamilies>();
        let is_last = |tool: &&Tool, family: &ToolFamily| {
            last.0.get(family.id).copied() == Some(tool.look.id)
        };
        let family = tools[0].look.family.filter(|_| variants.len() > 1);
        let last = family.and_then(|family| tools.iter().find(|tool| is_last(tool, family)));
        let tool = now.or(last).unwrap_or(&tools[0]);
        let (icon, label) = match family {
            Some(family) => (family.icon, family.label),
            None => (tool.look.icon, tool.look.label),
        };
        let keys = match variants.len() {
            0 | 1 => keys_of(ui, ctx, tool),
            _ => String::new(),
        };
        let line = ToolLine::new(icon, tr(label)).on(now.is_some());
        let line = line.opens(variants.len() > 1).keys(&keys);
        let line = line.show(ui, ui.available_width());
        if line.clicked() {
            take(ctx.world, ctx.extensions, ctx.session, tool, held);
        }
        let choices = ctx.session.get_or_default::<ToolChoices>();
        let way = choices.way(tool.look.id);
        let is_first = |it: &&Variant| it.tool.look.id == tool.look.id;
        let is_shown = |it: &&Variant| is_first(it) && it.way.map(|way| way.label) == way;
        let first = variants.iter().find(is_shown);
        let first = first.or_else(|| variants.iter().find(is_first));
        if let Some(first) = first {
            self.beside(&line, ctx, &variants, first, held);
        }
    }

    /// Shows the variants of a line beside it, with the example of the last one under the mouse since it opened.
    ///
    /// # Arguments
    ///
    /// * `line` - The line.
    /// * `ctx` - What the panel can read and change.
    /// * `variants` - The variants.
    /// * `first` - The one that a click on the line takes.
    /// * `held` - What the user holds.
    fn beside(
        &self,
        line: &Response,
        ctx: &mut PanelContext,
        variants: &[Variant],
        first: &Variant,
        held: HeldTool,
    ) {
        const LIST: f32 = 216.0;
        const CARD: f32 = 288.0;
        flyout(line, |ui| {
            let seen = ui.scope_id().with("seen");
            let frame = ui.ctx().cumulative_frame_nr();
            let last = ui.data(|data| data.get_temp::<(u64, usize)>(seen));
            let last = last.filter(|(seen_at, _)| seen_at + 1 >= frame);
            let mut aimed = last.map(|(_, index)| index);
            let has_list = variants.len() > 1;
            if has_list {
                let chosen = flyout_card(ui, |ui| {
                    ui.set_width(LIST);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    list(ui, ctx, variants, first, held, &mut aimed)
                });
                if let Some(chosen) = chosen {
                    chosen.take(ctx);
                    close_flyout(ui.ctx());
                }
            }
            let shown = aimed.and_then(|index| variants.get(index));
            let shown = shown.unwrap_or(first);
            let way = shown.way.map(|way| way.label);
            if let Some(example) = Example::of(ctx, shown.tool, way) {
                let mut card = |ui: &mut Ui| {
                    flyout_card(ui, |ui| {
                        ui.set_width(CARD);
                        self.lessons.show(ui, ctx, &example, false);
                    });
                };
                match has_list {
                    true => flyout_beside(ui, card),
                    false => card(ui),
                }
            }
            if let Some(aimed) = aimed {
                ui.data_mut(|data| data.insert_temp(seen, (frame, aimed)));
            }
        });
    }
}

/// The title of a section, or a line if the panel is too narrow for it.
///
/// # Arguments
///
/// * `ui` - The panel.
/// * `title` - The title, in the language of the user.
fn section_title(ui: &mut Ui, title: &str) {
    /// A panel that is not as wide only shows icons.
    const NARROW: f32 = 60.0;
    let theme = Theme::of(ui);
    ui.add_space(ABOVE_TITLE);
    if ui.available_width() < NARROW {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
        let line = (1.0, theme.line);
        ui.painter().hline(area.x_range(), area.top(), line);
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(ABOVE_TITLE);
        ui.label(RichText::new(title).size(11.0).color(theme.muted));
    });
}

/// What the user reads for the keys of a tool, or of the operation that it is for.
///
/// # Arguments
///
/// * `ui` - The panel.
/// * `ctx` - What the panel can read.
/// * `tool` - The tool.
fn keys_of(ui: &Ui, ctx: &PanelContext, tool: &Tool) -> String {
    match Example::of(ctx, tool, None) {
        Some(example) => keys::name(ui, example.shortcuts()),
        None => keys::name(ui, tool.shortcuts()),
    }
}

/// Shows the variants of a line. Returns the one that the user clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - What the panel can read.
/// * `variants` - The variants.
/// * `first` - The one that a click on the line takes.
/// * `held` - What the user holds.
/// * `aimed` - Gets the place of the one under the mouse.
fn list<'a, 'b>(
    ui: &mut Ui,
    ctx: &PanelContext,
    variants: &'b [Variant<'a>],
    first: &Variant,
    held: HeldTool,
    aimed: &mut Option<usize>,
) -> Option<&'b Variant<'a>> {
    let mut chosen = None;
    for (index, variant) in variants.iter().enumerate() {
        let look = &variant.tool.look;
        let way = variant.way;
        let is_first = std::ptr::eq(variant, first) && variant.tool.is_held(held);
        let label = tr(way.map_or(look.label, |way| way.label));
        let icon = way.and_then(|way| way.icon).unwrap_or(look.icon);
        let keys = match way {
            Some(_) => String::new(),
            None => keys_of(ui, ctx, variant.tool),
        };
        let line = ToolLine::new(icon, label).on(is_first).keys(&keys);
        let line = line.show(ui, ui.available_width());
        if line.hovered() {
            *aimed = Some(index);
        }
        if line.clicked() {
            chosen = Some(variant);
        }
    }
    chosen
}

impl<'a> Variant<'a> {
    /// What the user can take for a tool: the ways to use it, or the tool if there is only one.
    ///
    /// # Arguments
    ///
    /// * `tool` - The tool.
    /// * `ways` - The ways to use it. Empty if there is no choice.
    fn of(tool: &'a Tool, ways: Vec<&crate::operations::Choice>) -> Vec<Self> {
        if ways.is_empty() {
            return vec![Self { tool, way: None }];
        }
        let ways = ways.into_iter().map(|way| Way {
            label: way.entry.label,
            icon: way.entry.icon,
        });
        let ways = ways.map(|way| Self {
            tool,
            way: Some(way),
        });
        ways.collect()
    }

    /// Gives it to the user.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can change.
    fn take(&self, ctx: &mut PanelContext) {
        if let Some(way) = self.way {
            let choices = ctx.session.get_or_default::<ToolChoices>();
            choices.choose_way(self.tool.look.id, way.label);
        }
        take(
            ctx.world,
            ctx.extensions,
            ctx.session,
            self.tool,
            HeldTool::default(),
        );
    }
}
