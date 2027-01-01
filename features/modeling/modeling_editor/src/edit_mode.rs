//! What the user does to a mesh with the mouse and the keys.

use crate::add_mesh::add_by_key;
use crate::aimed::show_aimed;
use crate::area::{Area, Mode, draw_circle, selected};
use crate::drag::Drag;
use crate::held_tool::take;
use crate::keys::{is_key_pressed, is_pressed, leave_controls, pressed_at};
use crate::menu_layout::{ON_EDGES, ON_FACES, ON_VERTICES};
use crate::menus::{self as lists, Line, entries_of, menus_at_pointer, shortcuts};
use crate::mesh_actions::{Parts, SelectElements, SetMode};
use crate::operations::{Choice, apply, choices, given, set};
use crate::own_tool::OwnTool;
use crate::pick::Picker;
use crate::search::show_search;
use crate::state::{Awaited, Edited, Modeling};
use crate::wrap::mouse;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::ActionSettings;
use editor_api::egui::{Key, Modifiers, PointerButton, Popup, Pos2, Ui};
use editor_api::ui_kit::{Entry, Icon, context_menu, is_pressed_on, tr, tr_with};
use mesh_tools_types::{Selection, active};
use modeling_editor_types::{HeldTool, KeptSettings, LastOperation, Operate, WorkOn, menus};
use scene_editor_types::{ToolContext, ToolKey, ToolView};

/// What each key selects.
pub const DOMAINS: [(Key, Domain); 3] = [
    (Key::Num1, Domain::Vertex),
    (Key::Num2, Domain::Edge),
    (Key::Num3, Domain::Face),
];

/// Starts a box to select with.
pub const BOX: Key = Key::B;
/// Selects what a circle goes over.
pub const CIRCLE: Key = Key::C;

/// Selects in the mesh, and starts operations on it, from the lists, the keys, the menus
/// or a click.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
/// * `chosen` - What the user clicked in a list.
pub fn edit(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: &Edited,
    is_over: bool,
    mut chosen: Option<Line>,
) {
    state.follow_result(&edited.mesh, ctx.session.get::<LastOperation>());
    let mut lines = Line::of_mesh(ctx.world, ctx.extensions, state.selects);
    lines.retain(|line| !line.is_in(&menus::ADD));
    add_by_key(ui, ctx, Some(edited.object), is_over);
    if is_over {
        shortcuts(&lines).for_each(|shortcut| ctx.commands.hold_shortcut(shortcut));
        chosen = chosen.or(keys(ui, ctx, state, &lines));
    }
    let found = show_search(ui, ctx, &lines, Some(edited.object), is_over);
    chosen = menus_at_pointer(ui, &lines, is_over).or(found).or(chosen);
    if state.cursor_button.is_none() {
        pointer(ui, ctx, state, edited, &lines, &mut chosen);
        if chosen.is_none() || !ctx.view.secondary_clicked() {
            context_menu(ctx.view, |ui| {
                chosen = right_click(ui, ctx, edited, state.selects, &lines).or(chosen.take());
            });
        }
    }
    match chosen {
        Some(Line::Operation(choice)) => {
            leave_controls(ui);
            start(ui, ctx, state, edited, *choice);
        }
        Some(Line::Action(action)) => ctx.commands.request(action.request),
        Some(Line::Tool(tool)) => take(
            ctx.world,
            ctx.extensions,
            ctx.session,
            &tool,
            HeldTool::default(),
        ),
        Some(Line::Object(_)) | None => {}
    }
}

/// Shows what can be done to the selected elements. Returns the line that the user clicks.
///
/// # Arguments
///
/// * `ui` - The menu.
/// * `ctx` - What the tool can read.
/// * `edited` - The mesh that the user changes.
/// * `selects` - The kind of the elements.
/// * `lines` - What can be done.
fn right_click(
    ui: &mut Ui,
    ctx: &ToolContext,
    edited: &Edited,
    selects: Domain,
    lines: &[Line],
) -> Option<Line> {
    let (icon, name, parts) = match selects {
        Domain::Face => (Icon::Face, "Faces", ON_FACES),
        Domain::Edge => (Icon::Edge, "Edges", ON_EDGES),
        _ => (Icon::Vertex, "Vertices", ON_VERTICES),
    };
    let count = Selection::of(&edited.mesh);
    let count = count.list(selects).iter().filter(|it| **it).count();
    let detail = match count {
        0 => tr("nothing is selected").to_owned(),
        1 => tr("1 selected").to_owned(),
        _ => tr_with("{count} selected", &[("count", &count)]),
    };
    Entry::title(ui, icon, tr(name), &detail);
    let tools = Line::of_tools(ctx.world, ctx.extensions, WorkOn::Mesh);
    let lines: Vec<_> = lines.iter().cloned().chain(tools).collect();
    entries_of(ui, &lines, parts)
}

/// Selects with the mouse, or starts the operation of a click.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `lines` - The operations that can be done.
/// * `chosen` - Gets the operation of the click, if there is one.
fn pointer(
    ui: &Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: &Edited,
    lines: &[Line],
    chosen: &mut Option<Line>,
) {
    let modifiers = ui.input(|input| input.modifiers);
    if ui.input(|input| input.pointer.any_pressed()) {
        state.closes_menu = Popup::is_any_open(ui.ctx());
    } else if ui.input(|input| !input.pointer.any_down() && !input.pointer.any_released()) {
        state.closes_menu = false;
    }
    if state.closes_menu {
        return;
    }
    let buttons = [PointerButton::Primary, PointerButton::Secondary];
    let clicked = buttons
        .into_iter()
        .find(|button| ctx.view.clicked_by(*button) && !state.has_tool);
    let aims = |choice: &Choice| choice.entry.target.is_some();
    if let Some((button, pointer)) = clicked.zip(ctx.view.interact_pointer_pos()) {
        let line = lines
            .iter()
            .find(|line| is_clicked(line, button, modifiers));
        match line {
            Some(line) => *chosen = Some(line.clone()),
            None if state.held_operation.as_ref().is_some_and(aims) => {}
            None if button == PointerButton::Primary => {
                click(ctx, state, edited, pointer, modifiers);
            }
            None => {}
        }
    }
    match state.held_operation.clone() {
        Some(_) if chosen.is_some() => {}
        Some(held) => use_held(ui, ctx, state, edited, &held),
        None => start_area(ui, ctx, state, edited, modifiers),
    }
    start_lasso(ui, ctx, state, modifiers);
}

/// Whether a click starts the operation of a line.
///
/// # Arguments
///
/// * `line` - The line.
/// * `button` - The button of the mouse.
/// * `modifiers` - The keys that are held.
fn is_clicked(line: &Line, button: PointerButton, modifiers: Modifiers) -> bool {
    let Line::Operation(choice) = line else {
        return false;
    };
    let is_meant = |(by, keys)| by == button && modifiers.matches_exact(keys);
    choice.entry.click.is_some_and(is_meant)
}

/// Follows the keys that choose what is selected, or start an area. Returns the line of the
/// key that is pressed, if there is one.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `lines` - What can be done.
fn keys(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling, lines: &[Line]) -> Option<Line> {
    for (key, domain) in DOMAINS {
        if is_key_pressed(ui, key) {
            ctx.commands.act(&SetMode {
                parts: Some(Parts::of(domain)),
                ..SetMode::default()
            });
        }
    }
    if is_key_pressed(ui, BOX) {
        let (start, mode) = (None, Mode::Add);
        state.area = Some(Area::Box { start, mode });
    }
    if is_key_pressed(ui, CIRCLE) {
        state.area = Some(Area::Brush {
            radius: state.circle,
            stroke: None,
            held: None,
        });
    }
    let by_key = lines.iter();
    let mut by_key = by_key.filter(|line| is_pressed(ui, line.shortcuts()));
    by_key.next().cloned()
}

/// Every key that [`edit`] reads, with what each one does.
///
/// # Arguments
///
/// * `ctx` - What the tool can read.
/// * `selects` - The kind of the elements that the user selects.
pub fn keys_of(ctx: &ToolView, selects: Domain) -> Vec<ToolKey> {
    let key = |key, label| ToolKey::new(Modifiers::NONE, key, label);
    let domains = DOMAINS.map(|(it, _)| key(it, "Elements to select"));
    let areas = [
        key(BOX, "Select in a box"),
        key(CIRCLE, "Select in a circle"),
    ];
    let mut lines = Line::of_mesh(ctx.world, ctx.extensions, selects);
    lines.retain(|line| !line.is_in(&menus::ADD));
    let own = domains.into_iter().chain(areas);
    own.chain(lists::keys_of(&lines)).collect()
}

/// Does the operation that the user holds as a tool: a drag starts it, and so does a click for one that
/// works on what is under the mouse. Until then, the user sees what this one would do.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `held` - The operation.
fn use_held(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling, edited: &Edited, held: &Choice) {
    let is_alone = ui.input(|input| !input.modifiers.alt);
    let is_clicked = ctx.view.clicked_by(PointerButton::Primary) && held.entry.target.is_some();
    if is_clicked && is_alone {
        let mut choice = held.clone();
        choice.entry.follows_mouse = false;
        start(ui, ctx, state, edited, choice);
    } else if ctx.view.drag_started_by(PointerButton::Primary) && is_alone {
        start(ui, ctx, state, edited, held.clone());
        let drag = state.drag.take().zip(pressed_at(ui));
        let (cage, sees_through) = (&mut state.cage, state.sees_through);
        state.drag = drag.and_then(|(drag, at)| drag.held_from(ctx, cage, sees_through, at));
    } else if is_alone {
        let (cage, sees_through) = (&mut state.cage, state.sees_through);
        show_aimed(ui, ctx, cage, sees_through, edited, held);
    }
}

/// Starts to select a part of the view when the left button is dragged, with what the user holds.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `modifiers` - The keys that are held.
fn start_area(
    ui: &Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: &Edited,
    modifiers: Modifiers,
) {
    let selects = !modifiers.alt && !state.has_tool;
    let is_dragged = ctx.view.drag_started_by(PointerButton::Primary);
    let ends = ui.input(|input| [input.pointer.press_origin(), input.pointer.latest_pos()]);
    let mode = ui.input(|input| Mode::of_box(input, state.effect));
    if state.own_tool == OwnTool::Circle && selects {
        start_circle(ui, ctx, state);
    } else if is_dragged && selects {
        let is_grabbed =
            state.own_tool == OwnTool::Grab && grab(ctx, state, edited, ends[0], modifiers.shift);
        state.area = match state.own_tool {
            _ if is_grabbed => None,
            OwnTool::Lasso => Some(Area::Lasso {
                line: ends.into_iter().flatten().collect(),
                mode,
            }),
            _ => Some(Area::Box {
                start: ends[0],
                mode,
            }),
        };
    }
}

/// Starts to draw a lasso with the right button and the command key, whatever the user holds.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `state` - What the user is doing.
/// * `modifiers` - The keys that are held.
fn start_lasso(ui: &Ui, ctx: &ToolContext, state: &mut Modeling, modifiers: Modifiers) {
    if ctx.view.drag_started_by(PointerButton::Secondary)
        && let Some(mode) = Mode::of_lasso(modifiers)
    {
        let ends = ui.input(|input| [input.pointer.press_origin(), input.pointer.latest_pos()]);
        let line = ends.into_iter().flatten().collect();
        state.area = Some(Area::Lasso { line, mode });
    }
}

/// Shows the circle that selects, and starts to paint with it once the button is pressed.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - Where the user works.
/// * `state` - What the user is doing.
fn start_circle(ui: &Ui, ctx: &ToolContext, state: &mut Modeling) {
    let Some(pointer) = ctx.view.hover_pos() else {
        return;
    };
    draw_circle(ui, ctx.view.rect, pointer, state.circle);
    let is_pressed = ui.input(|input| input.pointer.primary_pressed());
    if is_pressed && is_pressed_on(ui, ctx.view, pointer) {
        state.area = Some(Area::Brush {
            radius: state.circle,
            stroke: None,
            held: Some(ui.input(|input| Mode::of_box(input, state.effect))),
        });
    }
}

/// Selects what the user drags, for it to follow the mouse next. Returns whether there is something.
///
/// # Arguments
///
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `pressed` - Where they pressed the mouse.
/// * `is_added` - Whether the rest of the selection stays.
fn grab(
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: &Edited,
    pressed: Option<Pos2>,
    is_added: bool,
) -> bool {
    let picker = Picker::new(&mut state.cage, edited, ctx.projection, state.sees_through);
    let Some(found) = pressed.and_then(|at| picker.at(state.selects, at)) else {
        return false;
    };
    let selection = Selection::of(&edited.mesh);
    if !selection.list(state.selects)[found as usize] {
        ctx.commands.act(&SelectElements {
            object: Some(edited.object),
            parts: Parts::of(state.selects),
            elements: Some(vec![found]),
            mode: match is_added {
                true => Mode::Add,
                false => Mode::Replace,
            },
            ..SelectElements::default()
        });
    }
    state.grabs = true;
    true
}

/// Selects what is under the mouse, instead of the rest. With Shift, the rest stays as it is,
/// and what is under the mouse is selected, or not anymore if it was.
///
/// # Arguments
///
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `pointer` - Where the mouse is.
/// * `modifiers` - The keys that the user holds.
pub fn click(
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: &Edited,
    pointer: Pos2,
    modifiers: Modifiers,
) {
    let cage = &mut state.cage;
    let picker = Picker::new(cage, edited, ctx.projection, state.sees_through);
    let found = picker.at(state.selects, pointer);
    let mode = match modifiers.shift {
        true => Mode::Toggle,
        false => Mode::Replace,
    };
    let found: Vec<_> = found.into_iter().collect();
    let is_new = selected(&edited.mesh, state.selects, &found, mode).is_some();
    if is_new || active(&edited.mesh, state.selects) != found.last().copied() {
        ctx.commands.act(&SelectElements {
            object: Some(edited.object),
            parts: Parts::of(state.selects),
            elements: Some(found),
            mode,
            ..SelectElements::default()
        });
    }
}

/// The first of some operations that can be done. `None` if none can.
///
/// # Arguments
///
/// * `ctx` - What the tool can read and change.
/// * `next` - The mesh to change, with the ids of the operations.
pub fn first_possible(ctx: &ToolContext, next: (&EditMesh, &[&str])) -> Option<Choice> {
    let (mesh, operations) = next;
    let choices = choices(ctx.world, ctx.extensions);
    let known = operations.iter();
    let mut known = known.filter_map(|id| choices.iter().find(|choice| choice.look.id() == *id));
    let can_be_done = |choice: &&Choice| {
        let settings = choice.settings(ctx.world, None);
        let result = settings.map(|it| apply(ctx.world, choice.look.id(), &it, mesh));
        result.is_some_and(|result| result.is_ok())
    };
    known.find(can_be_done).cloned()
}

/// Starts an operation, or does it at once if it does not follow the mouse.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `choice` - The operation.
pub fn start(
    ui: &Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: &Edited,
    choice: Choice,
) {
    let kept = ctx.session.get_or_default::<KeptSettings>();
    let Some(mut settings) = choice.settings(ctx.world, Some(kept)) else {
        return;
    };
    let pointer = mouse(ui.ctx());
    let pointer = pointer.unwrap_or(ctx.view.rect.center());
    for (name, wanted) in &choice.entry.given {
        set(&mut settings, name, given(*wanted, ctx, edited, pointer));
    }
    let awaited = choice.entry.result.map(|result| Awaited {
        mesh: edited.mesh.clone(),
        operation: choice.look.id(),
        result,
    });
    if choice.entry.follows_mouse {
        state.drag = Drag::start(
            ctx,
            choice,
            edited.clone(),
            settings,
            pointer,
            state.selects,
        );
        if state.drag.is_some() {
            state.awaited = awaited;
        }
        return;
    }
    if let Some(target) = choice.entry.target {
        let (domain, name) = target.setting();
        let cage = &mut state.cage;
        let picker = Picker::new(cage, edited, ctx.projection, state.sees_through);
        let Some(found) = picker.at(domain, pointer) else {
            return;
        };
        set(&mut settings, name, found.into());
    }
    let kept = ctx.session.get_or_default::<KeptSettings>();
    kept.keep(&settings, &choice.look.kept);
    ctx.commands.act(&Operate {
        object: Some(edited.object),
        kind: choice.look.id().to_owned(),
        settings: ActionSettings(settings),
        ..Operate::default()
    });
    state.awaited = awaited;
}
