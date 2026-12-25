//! What the user does to a mesh with the mouse and the keys.

use crate::area::{Area, Mode, selected};
use crate::drag::Drag;
use crate::keys::{is_key_pressed, is_pressed, leave_controls};
use crate::menus::{bar, buttons, context_menu_id, entries};
use crate::mesh_actions::{Parts, SelectElements, SetMode};
use crate::operations::{Choice, choices, menus, set};
use crate::pick::Picker;
use crate::state::{Awaited, Edited, Modeling};
use edit_mesh_types::Domain;

use editor_api::egui::{Id, Key, Modifiers, PointerButton, Pos2, Ui};
use editor_api::ui_kit::{context_menu, menu_at_pointer};
use editor_api::{ActionSettings, Commands};
use mesh_tools_types::active;
use modeling_editor_types::{KeptSettings, LastOperation, Operate, Target};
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
    let mut chosen = buttons(&mut bar(ui, ctx.view.rect), &choices);
    if is_over {
        hold_shortcuts(ctx.commands, &choices);
        chosen = chosen.or(keys(ui, ctx, state, &choices));
    }
    for menu in menus(&choices) {
        let opens = is_over && is_pressed(ui, menu.shortcuts);
        let id = Id::unique(("modeling menu", menu.id));
        menu_at_pointer(ui, id, opens, |ui| {
            chosen = entries(ui, &choices, menu.id).or(chosen.take());
        });
    }
    context_menu(ctx.view, |ui| {
        chosen = entries(ui, &choices, context_menu_id(state.selects)).or(chosen.take());
    });
    let modifiers = ui.input(|input| input.modifiers);
    if ctx.view.clicked()
        && let Some(pointer) = ctx.view.interact_pointer_pos()
    {
        let is_clicked = |choice: &&Choice| {
            let click = choice.entry.click;
            click.is_some_and(|click| modifiers.matches_exact(click))
        };
        match choices.iter().find(is_clicked) {
            Some(choice) => chosen = Some(choice.clone()),
            None => click(ctx, state, edited, pointer, modifiers),
        }
    }
    start_area(ui, ctx, state, modifiers);
    if let Some(choice) = chosen {
        leave_controls(ui);
        start(ui, ctx, state, edited, choice);
    }
}

/// Follows the keys that choose what is selected, or start an area. Returns the operation of the
/// key that is pressed, if there is one.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `choices` - The operations that can be done.
fn keys(
    ui: &Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    choices: &[Choice],
) -> Option<Choice> {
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
    let by_key = choices.iter();
    let mut by_key = by_key.filter(|choice| is_pressed(ui, &choice.entry.shortcuts));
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
    if ctx.view.drag_started_by(PointerButton::Primary) && !modifiers.alt {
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

/// Keeps the keys of the operations for the mesh while the mouse is over the view, so
/// that they do nothing to its object.
///
/// # Arguments
///
/// * `commands` - What tells the editor to leave them.
/// * `choices` - The operations.
fn hold_shortcuts(commands: &mut Commands, choices: &[Choice]) {
    let of_menus = menus(choices).into_iter().flat_map(|menu| menu.shortcuts);
    let of_choices = choices.iter().flat_map(|choice| &choice.entry.shortcuts);
    for shortcut in of_menus.chain(of_choices) {
        commands.hold_shortcut(*shortcut);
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

/// Starts an operation, or does it at once if it does not follow the mouse.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change.
/// * `choice` - The operation.
fn start(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling, edited: &Edited, choice: Choice) {
    let kept = ctx.session.get_or_default::<KeptSettings>();
    let Some(mut settings) = choice.settings(ctx.world, Some(kept)) else {
        return;
    };
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let pointer = pointer.unwrap_or(ctx.view.rect.center());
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
