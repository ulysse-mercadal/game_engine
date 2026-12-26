//! The tools that plugins bring to the view, and the one that the user holds.

use crate::keys;
use crate::pick::Picker;
use crate::state::{Edited, Modeling};
use editor_api::egui::{Align, Frame, Key, Layout, Rect, Ui, UiBuilder, pos2, vec2};
use editor_api::ui_kit::{Theme, tool_toggle, tr};
use engine_api::{Extensions, ResourceMap};
use modeling_editor_types::{
    HeldTool, MeshInView, MeshToolContext, MeshToolLook, MeshTools, ToolStep, WorkOn,
};
use scene_editor_types::ToolContext;

/// Between the buttons at the top of the view and those of the tools.
const SPACE: f32 = 8.0;
/// The height of what tells how to use a tool, at the bottom of the view.
const HINT: f32 = 50.0;

/// The tools for what the user changes, in order.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `work_on` - What the user changes.
fn looks(extensions: &Extensions, work_on: WorkOn) -> Vec<MeshToolLook> {
    let tools = extensions.get::<MeshTools>();
    let looks = tools.filter_map(|tool| tool.call(|tool| tool.look()));
    let looks = looks.filter(|look| look.work_on.is_none_or(|only| only == work_on));
    let mut looks: Vec<_> = looks.collect();
    looks.sort_by_key(|look| look.order);
    looks
}

/// Shows the tools at the left of the view, and does what the one that the user holds does. Returns
/// `None` if they hold none.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change, if they do.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
pub fn use_tools(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: Option<&Edited>,
    is_over: bool,
) -> Option<ToolStep> {
    let work_on = match edited {
        Some(_) => WorkOn::Mesh,
        None => WorkOn::Objects,
    };
    let looks = looks(ctx.extensions, work_on);
    let old = *ctx.session.get_or_default::<HeldTool>();
    let mut held = old;
    if !state.is_tool_busy {
        let top = state.bar_bottom.max(ctx.view.rect.top()) + SPACE;
        held = choose(ui, ctx, &looks, old, is_over, top);
    }
    if !looks.iter().any(|look| Some(look.id) == held.id) {
        held = HeldTool::default();
    }
    if state.places_cursor && held.id == old.id {
        held = HeldTool::default();
    }
    state.places_cursor &= held.id.is_none();
    if held.id != old.id {
        leave(ctx.extensions, ctx.session, old);
    }
    let step = held
        .id
        .and_then(|id| run(ui, ctx, state, edited, id, is_over));
    state.is_tool_busy = step == Some(ToolStep::Busy);
    let is_left = step == Some(ToolStep::Done) && held.is_for_once;
    let is_stopped =
        step == Some(ToolStep::Waits) && is_over && keys::is_key_pressed(ui, Key::Escape);
    if is_left || is_stopped {
        leave(ctx.extensions, ctx.session, held);
        held = HeldTool::default();
    }
    let mut held_looks = looks.iter().filter(|look| Some(look.id) == held.id);
    state.has_tool = held_looks.any(|look| !look.selects);
    ctx.session.insert(held);
    step
}

/// The tool that the user holds once they clicked a button or pressed a key.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `looks` - The tools.
/// * `held` - The one that they hold.
/// * `is_over` - Whether the keys are for the view.
/// * `top` - Where the buttons start on the screen.
fn choose(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    looks: &[MeshToolLook],
    held: HeldTool,
    is_over: bool,
    top: f32,
) -> HeldTool {
    let mut place = ctx.view.rect;
    place.min = pos2(place.left() + 10.0, top);
    place.max.y -= HINT;
    let clicked = buttons(ui, place, looks, held);
    if clicked.is_some() {
        return HeldTool {
            id: clicked.filter(|id| held.id != Some(*id)),
            is_for_once: false,
        };
    }
    for shortcut in looks
        .iter()
        .flat_map(|look| &look.shortcuts)
        .filter(|_| is_over)
    {
        ctx.commands.hold_shortcut(*shortcut);
    }
    let mut looks = looks.iter();
    match looks.find(|look| is_over && keys::is_pressed(ui, &look.shortcuts)) {
        Some(look) => HeldTool {
            id: Some(look.id),
            is_for_once: true,
        },
        None => held,
    }
}

/// A column with a button for each tool, or several in a small view. Returns the one that the user clicks.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `place` - Where they can go.
/// * `looks` - The tools.
/// * `held` - The one that the user holds.
fn buttons(
    ui: &mut Ui,
    place: Rect,
    looks: &[MeshToolLook],
    held: HeldTool,
) -> Option<&'static str> {
    let layout = Layout::top_down(Align::Min).with_main_wrap(true);
    let mut column = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
    let mut clicked = None;
    let frame = Frame::new().fill(Theme::of(ui).panel).corner_radius(8);
    frame.inner_margin(2).show(&mut column, |ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        for look in looks {
            let name = tr(look.label);
            let help = match keys::name(ui, &look.shortcuts) {
                keys if keys.is_empty() => name.to_owned(),
                keys => format!("{name} ({keys})"),
            };
            let button = tool_toggle(ui, look.icon, name, held.id == Some(look.id));
            if button.on_hover_text(help).clicked() {
                clicked = Some(look.id);
            }
        }
    });
    clicked
}

/// Lets the tool that the user holds follow the mouse. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change, if they do.
/// * `id` - The tool.
/// * `has_keys` - Whether the keys are for the view.
fn run(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: Option<&Edited>,
    id: &str,
    has_keys: bool,
) -> Option<ToolStep> {
    let mut tools = ctx.extensions.get::<MeshTools>();
    let tool = tools.find(|tool| tool.call(|tool| tool.look().id == id) == Some(true))?;
    let (cage, projection) = (&mut state.cage, ctx.projection);
    let sees_through = state.sees_through;
    let picker = edited.map(|edited| Picker::new(cage, edited, projection, sees_through));
    let edited = edited
        .zip(picker.as_ref())
        .map(|(edited, picker)| MeshInView {
            object: edited.object,
            mesh: edited.mesh.clone(),
            place: edited.place,
            sight: picker,
        });
    let mut ctx = MeshToolContext {
        tool: ctx,
        edited,
        has_keys,
    };
    tool.call(|tool| tool.ui(ui, &mut ctx))
}

/// Forgets what the user started with a tool.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
/// * `session` - What the tool remembers.
/// * `held` - The tool.
fn leave(extensions: &Extensions, session: &mut ResourceMap, held: HeldTool) {
    for tool in extensions.get::<MeshTools>() {
        tool.call(|tool| {
            if Some(tool.look().id) == held.id {
                tool.leave(session);
            }
        });
    }
}
