use crate::add_mesh::shapes_to_draw;
use crate::area::{Mode, SMALLEST_BRUSH};
use crate::held_tool::Tool;
use crate::mesh_actions::SetMode;
use crate::operations::Choice;
use crate::own_tool::OwnTool;
use crate::state::Modeling;
use editor_api::egui::{Id, ScrollArea, Ui};
use editor_api::ui_kit::{Block, Icon, Number, Property, check_row, choice, number, tr};
use editor_api::{Panel, PanelContext};
use inspector_editor_types::{About, edit_value};
use modeling_editor_types::{
    HeldTool, KeptSettings, ShapeToDraw, ToolChoices, WorkOn, operation_descriptor,
};

/// The settings of the tool that the user holds.
pub struct ToolPanel;

impl Panel for ToolPanel {
    fn title(&self) -> &str {
        "Tool"
    }

    fn icon(&self) -> Icon {
        Icon::Settings
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            held_tool(ui, ctx);
        });
    }
}

/// The block of the tool that the user holds.
///
/// # Arguments
///
/// * `ui` - The panel.
/// * `ctx` - What the editor gives to the panel.
fn held_tool(ui: &mut Ui, ctx: &mut PanelContext) {
    let main = ctx.selection.main();
    let state = ctx.session.get::<Modeling>();
    let edited = state.and_then(|state| state.edited(ctx.world, main));
    let work_on = match edited {
        Some(_) => WorkOn::Mesh,
        None => WorkOn::Objects,
    };
    let held = *ctx.session.get_or_default::<HeldTool>();
    let tools = Tool::all(ctx.world, ctx.extensions, work_on);
    let mut found = tools.iter().filter(|tool| tool.is_held(held));
    let Some(tool) = found.next().or(tools.first()) else {
        return;
    };
    let selects = ctx.session.get_or_default::<Modeling>().selects;
    let does = tool.operation(ctx.extensions, ctx.session, selects);
    let does = does.filter(|_| work_on == WorkOn::Mesh || tool.look.draws_shapes);
    let (label, icon) = (tool.look.label, tool.look.icon);
    Block::new(Id::unique("held tool"), icon, tr(label)).show(ui, |ui| {
        if tool.look.draws_shapes {
            shape_choice(ui, ctx);
        }
        if work_on == WorkOn::Mesh {
            ways(ui, ctx, tool, does.as_ref());
        }
        match (does, tool.own()) {
            (Some((does, id)), _) => operation(ui, ctx, &does, id),
            (None, Some(own)) if work_on == WorkOn::Mesh => selection(ui, ctx, own),
            _ => {}
        }
    });
}

/// Lets the user choose the shape that the tool draws.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the editor gives to the panel.
fn shape_choice(ui: &mut Ui, ctx: &mut PanelContext) {
    let mut shapes = shapes_to_draw(ctx.world, ctx.extensions);
    let names: Vec<_> = shapes.iter().map(|shape| tr(shape.label)).collect();
    let current = ctx.session.get::<ShapeToDraw>();
    let current = current.map(|shape| tr(shape.label));
    let label = tr("Shape");
    let field = |ui: &mut Ui| choice(ui, label, current, &names);
    if let (Some(chosen), _) = Property::new(label).show(ui, field) {
        ctx.session.insert(shapes.swap_remove(chosen));
    }
}

/// Lets the user choose what the tool does, if there is a choice.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the editor gives to the panel.
/// * `tool` - The tool.
/// * `does` - What it does now.
fn ways(ui: &mut Ui, ctx: &mut PanelContext, tool: &Tool, does: Option<&(Choice, &'static str)>) {
    let selects = ctx.session.get_or_default::<Modeling>().selects;
    let ways: Vec<_> = tool
        .ways(selects)
        .iter()
        .map(|way| way.entry.label)
        .collect();
    let Some((does, _)) = does.filter(|_| !ways.is_empty()) else {
        return;
    };
    let names: Vec<_> = ways.iter().map(|way| tr(way)).collect();
    let label = tr("Method");
    let field = |ui: &mut Ui| choice(ui, label, Some(tr(does.entry.label)), &names);
    if let (Some(chosen), _) = Property::new(label).show(ui, field) {
        let choices = ctx.session.get_or_default::<ToolChoices>();
        choices.choose_way(tool.look.id, ways[chosen]);
    }
}

/// The settings of the operation that a tool does, without those that the mouse gives.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - What the editor gives to the panel.
/// * `does` - The operation, with what the user chose already.
/// * `id` - What the choices are kept for.
fn operation(ui: &mut Ui, ctx: &mut PanelContext, does: &Choice, id: &'static str) {
    let Some(descriptor) = operation_descriptor(ctx.world, does.look.id()) else {
        return;
    };
    let kept = ctx.session.get_or_default::<KeptSettings>();
    let Some(old) = does.settings(ctx.world, Some(kept)) else {
        return;
    };
    let mut look = does.look.settings.clone();
    for field in &mut look.fields {
        field.is_hidden |= does.is_found(field.name);
    }
    if look.fields.iter().all(|field| field.is_hidden) {
        return;
    }
    let about = About {
        component: &descriptor,
        look: Some(&look),
    };
    let mut new = old.clone();
    let change = ui.push_id(id, |ui| edit_value(ui, ctx, &mut new, about));
    if change.inner.is_none() {
        return;
    }
    let kept = ctx.session.get_or_default::<KeptSettings>();
    kept.keep(&new, &does.look.kept);
    let names = look.fields.iter().map(|field| field.name);
    let choices = ctx.session.get_or_default::<ToolChoices>();
    for name in names.filter(|name| !does.look.kept.contains(name)) {
        if let Some(value) = new.get(name).filter(|value| old.get(name) != Some(value)) {
            choices.choose(id, name, value.clone());
        }
    }
}

/// The settings of a tool that selects.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `ctx` - What the editor gives to the panel.
/// * `own` - The tool.
fn selection(ui: &mut Ui, ctx: &mut PanelContext, own: OwnTool) {
    if own == OwnTool::Cursor {
        return;
    }
    let state = ctx.session.get_or_default::<Modeling>();
    let effects = Mode::effects(own);
    if !effects.is_empty() {
        let label = tr("Effect");
        let effect = state.effects.get(&own).copied().unwrap_or_default();
        let names: Vec<_> = effects.iter().map(|(_, name)| tr(name)).collect();
        let current = effects.iter().position(|(mode, _)| *mode == effect);
        let current = names[current.unwrap_or(0)];
        let field = |ui: &mut Ui| choice(ui, label, Some(current), &names);
        if let (Some(chosen), _) = Property::new(label).show(ui, field) {
            state.effects.insert(own, effects[chosen].0);
        }
    }
    if own == OwnTool::Circle {
        let label = tr("Radius");
        let options = Number {
            unit: "px",
            decimals: 0,
            speed: 0.5,
            range: SMALLEST_BRUSH.into()..=1000.0,
            ..Number::default()
        };
        let field = |ui: &mut Ui| number(ui, label, f64::from(state.circle), &options);
        if let (Some(edited), _) = Property::new(label).show(ui, field) {
            state.circle = edited.value as f32;
        }
    }
    let label = tr("Hidden parts");
    let sees_through = state.sees_through;
    let field = |ui: &mut Ui| check_row(ui, tr("See through the mesh"), sees_through);
    if Property::new(label).show(ui, field).0 {
        ctx.commands.act(&SetMode {
            sees_through: Some(!sees_through),
            ..SetMode::default()
        });
    }
}
