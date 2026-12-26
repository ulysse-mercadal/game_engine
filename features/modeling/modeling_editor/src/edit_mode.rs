//! What the user does to a mesh with the mouse and the keys.

use crate::area::{Area, Mode, selected};
use crate::drag::Drag;
use crate::keys::{is_key_pressed, is_pressed, leave_controls};
use crate::menus::{Line, bar, buttons, context_menu_id, entries, menus_at_pointer, shortcuts};
use crate::mesh_actions::{Parts, SelectElements, SetMode};
use crate::operations::{Choice, apply, choices, given, set};
use crate::pick::Picker;
use crate::state::{Awaited, Edited, Modeling};
use edit_mesh_types::{Domain, EditMesh};
use editor_api::ActionSettings;
use editor_api::egui::{Key, Modifiers, PointerButton, Pos2, Ui};
use editor_api::ui_kit::context_menu;
use mesh_tools_types::active;
use modeling_editor_types::{KeptSettings, LastOperation, Operate, Target, WorkOn};
use scene_editor_types::ToolContext;

/// What each key selects.
pub const DOMAINS: [(Key, Domain); 3] = [
    (Key::Num1, Domain::Vertex),
    (Key::Num2, Domain::Edge),
    (Key::Num3, Domain::Face),
];

/// Selects in the mesh, and starts operations on it, from the bar, the keys, the menus
/// or a click.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
pub fn edit(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    edited: &Edited,
    is_over: bool,
) {
    state.follow_result(&edited.mesh, ctx.session.get::<LastOperation>());
    let choices = choices(ctx.world, ctx.extensions);
    let choices: Vec<_> = choices
        .into_iter()
        .filter(|choice| choice.is_for(state.selects))
        .collect();
    let lines = Line::all(choices, ctx.extensions, WorkOn::Mesh);
    let mut bar = bar(ui, ctx.view.rect);
    let mut chosen = buttons(&mut bar, &lines);
    state.bar_bottom = bar.min_rect().bottom();
    if is_over {
        shortcuts(&lines).for_each(|shortcut| ctx.commands.hold_shortcut(shortcut));
        chosen = chosen.or(keys(ui, ctx, state, &lines));
    }
    chosen = menus_at_pointer(ui, &lines, is_over).or(chosen);
    if state.cursor_button.is_none() {
        pointer(ui, ctx, state, edited, &lines, &mut chosen);
        if chosen.is_none() || !ctx.view.secondary_clicked() {
            context_menu(ctx.view, |ui| {
                chosen = entries(ui, &lines, context_menu_id(state.selects)).or(chosen.take());
            });
        }
    }
    match chosen {
        Some(Line::Operation(choice)) => {
            leave_controls(ui);
            start(ui, ctx, state, edited, *choice);
        }
        Some(Line::Action(action)) => ctx.commands.request(action.request),
        None => {}
    }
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
    let buttons = [PointerButton::Primary, PointerButton::Secondary];
    let clicked = buttons
        .into_iter()
        .find(|button| ctx.view.clicked_by(*button) && !state.has_tool);
    if let Some((button, pointer)) = clicked.zip(ctx.view.interact_pointer_pos()) {
        let line = lines
            .iter()
            .find(|line| is_clicked(line, button, modifiers));
        match line {
            Some(line) => *chosen = Some(line.clone()),
            None if button == PointerButton::Primary => {
                click(ctx, state, edited, pointer, modifiers);
            }
            None => {}
        }
    }
    start_area(ui, ctx, state, modifiers);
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
    if is_key_pressed(ui, Key::B) {
        let (start, mode) = (None, Mode::Add);
        state.area = Some(Area::Box { start, mode });
    }
    if is_key_pressed(ui, Key::C) {
        state.area = Some(Area::BRUSH);
    }
    let by_key = lines.iter();
    let mut by_key = by_key.filter(|line| is_pressed(ui, line.shortcuts()));
    by_key.next().cloned()
}

/// Starts to select a part of the view when the mouse is dragged: a box, or a lasso with the
/// right button and the command key.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `modifiers` - The keys that are held.
fn start_area(ui: &Ui, ctx: &ToolContext, state: &mut Modeling, modifiers: Modifiers) {
    let selects = !modifiers.alt && !state.has_tool;
    if ctx.view.drag_started_by(PointerButton::Primary) && selects {
        let start = ui.input(|input| input.pointer.press_origin());
        let mode = ui.input(Mode::of_box);
        state.area = Some(Area::Box { start, mode });
    }
    if ctx.view.drag_started_by(PointerButton::Secondary)
        && let Some(mode) = Mode::of_lasso(modifiers)
    {
        let ends = ui.input(|input| [input.pointer.press_origin(), input.pointer.latest_pos()]);
        let line = ends.into_iter().flatten().collect();
        state.area = Some(Area::Lasso { line, mode });
    }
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
fn click(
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
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let pointer = pointer.unwrap_or(ctx.view.rect.center());
    for (name, wanted) in &choice.entry.given {
        set(&mut settings, name, given(*wanted, ctx, edited, pointer));
    }
    if choice.entry.follows_mouse {
        state.drag = Drag::start(ctx, choice, edited.clone(), settings, pointer);
        return;
    }
    if let Some(target) = choice.entry.target {
        let (domain, name) = match target {
            Target::Edge(name) => (Domain::Edge, name),
            Target::Vertex(name) => (Domain::Vertex, name),
            Target::Face(name) => (Domain::Face, name),
        };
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
    state.awaited = choice.entry.result.map(|result| Awaited {
        mesh: edited.mesh.clone(),
        operation: choice.look.id(),
        result,
    });
}
