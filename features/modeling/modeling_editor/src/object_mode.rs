//! What the user does to the objects without leaving the workspace.

use crate::add_mesh::{add_by_key, add_window};
use crate::keys::{self, is_pressed};
use crate::menus::{self as lists, Line, menus_at_pointer, right_click_entries, shortcuts};
use crate::mesh_actions::{CopyMeshes, SetMode};
use crate::object_drag::ObjectDrag;
use crate::object_entries::{ObjectAction, WITHOUT_SELECTION};
use crate::objects;
use crate::search::show_search;
use crate::state::Modeling;
use editor_api::WorldView;
use editor_api::egui::{PointerButton, Popup, Ui};
use editor_api::ui_kit::context_menu;
use engine_api::Extensions;
use engine_api::ecs::{ChildOf, Entity};
use scene_editor_types::{
    AskedName, DeleteObjects, DuplicateObjects, MakeGroup, MoveObjects, ShowObjects, ToolContext,
    ToolKey, ancestors, is_hidden,
};
use scene_types::{Hidden, Transform};
use std::collections::HashSet;

/// Adds and changes objects, from the lists, the keys or a menu. The view selects them by
/// itself.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `is_over` - Whether the mouse is over the view, and the keys are for it.
/// * `asked` - What the user clicked in a list.
pub fn change_objects(
    ui: &mut Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    is_over: bool,
    asked: Option<Line>,
) {
    add_by_key(ui, ctx, None, is_over);
    let lines = Line::of_objects(ctx.extensions);
    if is_over {
        shortcuts(&lines).for_each(|shortcut| ctx.commands.hold_shortcut(shortcut));
    }
    let by_key = || {
        let mut by_key = lines.iter().filter(|_| is_over);
        by_key
            .find(|line| is_pressed(ui, line.shortcuts()))
            .cloned()
    };
    let found = show_search(ui, ctx, &lines, None, is_over);
    let chosen = menus_at_pointer(ui, &lines, is_over)
        .or(found)
        .or(asked)
        .or_else(by_key);
    let chosen = menu_of_click(ctx, state, &lines).or(chosen);
    match chosen {
        Some(Line::Action(action)) => ctx.commands.request(action.request),
        Some(Line::Object(entry)) => {
            keys::leave_controls(ui);
            run_on_objects(ui, ctx, state, entry.action, entry.label);
        }
        Some(Line::Operation(_)) | None => {}
    }
}

/// The menu of the right button of the mouse. It is for what is under the mouse, which it selects, or for the
/// selected objects if this is one of them.
///
/// # Arguments
///
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `lines` - What can be done.
fn menu_of_click(ctx: &mut ToolContext, state: &Modeling, lines: &[Line]) -> Option<Line> {
    if state.cursor_button.is_some() {
        return None;
    }
    let is_clicked = ctx.view.clicked_by(PointerButton::Secondary);
    if let Some(pointer) = ctx.view.interact_pointer_pos().filter(|_| is_clicked) {
        let under = (ctx.pick)(pointer);
        if let Some(under) = under.filter(|under| !ctx.selection.contains(*under)) {
            ctx.selection.select(under);
        }
    }
    let mut chosen = None;
    let has_selection = !ctx.selection.entities().is_empty();
    context_menu(ctx.view, |ui| {
        chosen = match has_selection {
            true => right_click_entries(ui, lines, None),
            false => {
                let lines: Vec<_> = WITHOUT_SELECTION.iter().map(Line::Object).collect();
                right_click_entries(ui, &lines, None)
            }
        };
    });
    chosen
}

/// Every key that [`change_objects`] reads, with what each one does.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
pub fn keys_of(extensions: &Extensions) -> Vec<ToolKey> {
    lists::keys_of(&Line::of_objects(extensions)).collect()
}

/// The objects that the user can select in the view, without those that are hidden.
///
/// # Arguments
///
/// * `world` - The scene.
fn shown_objects(world: WorldView) -> Vec<Entity> {
    let hidden = Hidden::spread(&world.query(), |it| world.sources::<ChildOf>(it));
    let objects = world.query::<(Entity, &Transform)>();
    let objects = objects.iter().map(|(entity, _)| entity);
    objects.filter(|it| !hidden.contains(it)).collect()
}

/// The shown objects that have nothing to do with the selected ones.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `selected` - The selected ones.
fn others(world: WorldView, selected: &[Entity]) -> Vec<Entity> {
    let above = selected.iter().flat_map(|it| ancestors(world, *it));
    let kept: HashSet<_> = above.chain(selected.iter().copied()).collect();
    let is_below = |it: Entity| ancestors(world, it).any(|above| selected.contains(&above));
    let mut others = shown_objects(world);
    others.retain(|it| !kept.contains(it) && !is_below(*it));
    others
}

/// Does something to the selected objects.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `action` - What to do.
/// * `label` - What the user reads for it, in English.
pub fn run_on_objects(
    ui: &Ui,
    ctx: &mut ToolContext,
    state: &mut Modeling,
    action: ObjectAction,
    label: &'static str,
) {
    let selected = ctx.selection.entities().to_vec();
    if selected.is_empty() && !action.is_for_nothing() {
        return;
    }
    match action {
        ObjectAction::EditMesh => {
            let main = ctx.selection.main();
            let object = main.filter(|main| objects::can_edit(ctx.world, *main));
            if object.is_some() {
                ctx.commands.act(&SetMode {
                    object,
                    is_editing: Some(true),
                    ..SetMode::default()
                });
            }
        }
        ObjectAction::Follow(kind) => {
            let pointer = ui.input(|input| input.pointer.latest_pos());
            let pointer = pointer.unwrap_or(ctx.view.rect.center());
            state.object_drag = ObjectDrag::start(ctx, kind, label, pointer);
        }
        ObjectAction::Duplicate => {
            let objects = selected;
            ctx.commands.act(&CopyMeshes { objects });
            state.moves_copies = true;
        }
        ObjectAction::DuplicateLinked => {
            let objects = selected;
            ctx.commands.act(&DuplicateObjects { objects });
            state.moves_copies = true;
        }
        ObjectAction::Delete => {
            let objects = selected;
            ctx.commands.act(&DeleteObjects { objects });
        }
        ObjectAction::Rename => {
            ctx.session.insert(AskedName(ctx.selection.main()));
        }
        ObjectAction::Attach => {
            let parent = ctx.selection.main();
            let mut objects = selected;
            objects.retain(|it| Some(*it) != parent);
            if !objects.is_empty() {
                ctx.commands.act(&MoveObjects { objects, parent });
            }
        }
        ObjectAction::Detach => ctx.commands.act(&MoveObjects {
            objects: selected,
            parent: None,
        }),
        ObjectAction::Group => ctx.commands.act(&MakeGroup { objects: selected }),
        ObjectAction::Hide => ctx.commands.act(&ShowObjects {
            objects: selected,
            is_visible: None,
        }),
        ObjectAction::HideOthers => {
            let objects = others(ctx.world, &selected);
            if !objects.is_empty() {
                ctx.commands.act(&ShowObjects {
                    objects,
                    is_visible: Some(false),
                });
            }
        }
        ObjectAction::ShowAll => show_all(ctx),
        ObjectAction::SelectAll => ctx.selection.select_all(shown_objects(ctx.world)),
        ObjectAction::SelectNothing => ctx.selection.clear(),
        ObjectAction::SelectOthers => {
            let mut others = shown_objects(ctx.world);
            others.retain(|it| !selected.contains(it));
            ctx.selection.select_all(others);
        }
        ObjectAction::Add => Popup::open_id(ui.ctx(), add_window()),
    }
}

/// Shows again every object that is hidden.
///
/// # Arguments
///
/// * `ctx` - What the tool can read and change.
fn show_all(ctx: &mut ToolContext) {
    let world = ctx.world;
    let objects = world.query::<(Entity, &Transform)>();
    let objects = objects.iter().map(|(entity, _)| entity);
    let objects: Vec<_> = objects.filter(|it| is_hidden(world, *it)).collect();
    if !objects.is_empty() {
        ctx.commands.act(&ShowObjects {
            objects,
            is_visible: Some(true),
        });
    }
}
