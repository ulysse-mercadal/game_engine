//! What the user does to the objects without leaving the workspace.

use crate::add_mesh::{add_by_key, add_window};
use crate::area::{Area, Mode};
use crate::clipboard::{KeepCopies, PasteCopies};
use crate::edit_mode::BOX;
use crate::held_tool::take;
use crate::keys::{self, is_key_pressed, is_pressed};
use crate::layers;
use crate::menu_layout::{ON_NOTHING, ON_OBJECTS};
use crate::menus::{self as lists, Line, entries_of, menus_at_pointer, shortcuts};
use crate::mesh_actions::{CopyMeshes, SetMode};
use crate::object_area;
use crate::object_drag::ObjectDrag;
use crate::object_entries::{ObjectAction, object_lines};
use crate::objects;
use crate::search::show_search;
use crate::state::Modeling;
use crate::wrap::mouse;
use editor_api::WorldView;
use editor_api::egui::{Modifiers, PointerButton, Popup, Ui};
use editor_api::ui_kit::{Entry, Icon, context_menu, tr, tr_with};
use engine_api::ResourceMap;
use engine_api::ecs::{ChildOf, Entity};
use modeling_editor_types::HeldTool;
use scene_editor_types::{
    AskedName, DeleteObjects, DuplicateObjects, MakeGroup, MoveObjects, ShowObjects, ToolContext,
    ToolKey, ToolView, ancestors, is_hidden,
};
use scene_types::{Hidden, LeftOut, Name, Transform};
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
    layers::show(ui, ctx);
    let lines = object_lines(&ctx.to_read());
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
        Some(Line::Object(line)) => {
            keys::leave_controls(ui);
            run_on_objects(ui, ctx, state, line.entry.action);
        }
        Some(Line::Tool(tool)) => take(
            ctx.world,
            ctx.extensions,
            ctx.session,
            &tool,
            HeldTool::default(),
        ),
        Some(Line::Operation(_)) | None => {
            if is_over && is_key_pressed(ui, BOX) {
                let mode = Mode::Add;
                state.area = Some(Area::Box { start: None, mode });
            }
            object_area::start(ui, ctx, state);
        }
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
    let selected = ctx.selection.entities();
    context_menu(ctx.view, |ui| {
        let (icon, name, parts) = match selected {
            [] => (Icon::Scene, tr("Scene").to_owned(), ON_NOTHING),
            [object] => (Icon::Cube, name(ctx.world, *object), ON_OBJECTS),
            _ => {
                let count = selected.len();
                let name = tr_with("{count} objects", &[("count", &count)]);
                (Icon::Cube, name, ON_OBJECTS)
            }
        };
        Entry::title(ui, icon, &name, "");
        chosen = entries_of(ui, lines, parts);
    });
    chosen
}

/// The name of an object.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
fn name(world: WorldView, object: Entity) -> String {
    let name = world.get::<Name>(object).map(|name| name.0.clone());
    let name = name.filter(|name| !name.is_empty());
    name.unwrap_or_else(|| tr("Object").to_owned())
}

/// Every key that [`change_objects`] reads, with what each one does.
///
/// # Arguments
///
/// * `ctx` - What the tool can read.
pub fn keys_of(ctx: &ToolView) -> Vec<ToolKey> {
    let area = ToolKey::new(Modifiers::NONE, BOX, "Select in a box");
    lists::keys_of(&object_lines(ctx)).chain([area]).collect()
}

/// The objects that the user can select in the view, without those that it does not show.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `session` - What the user chose, such as the objects that they isolated.
pub fn shown_objects(world: WorldView, session: &ResourceMap) -> Vec<Entity> {
    let hidden = Hidden::spread(&world.query(), |it| world.sources::<ChildOf>(it));
    let objects = world.query::<(Entity, &Transform)>();
    let objects = objects.iter().map(|(entity, _)| entity);
    let left_out = session.get::<LeftOut>();
    let is_left_out = |it: &Entity| left_out.is_some_and(|left_out| left_out.0.contains(it));
    let is_hidden = |it: &Entity| hidden.contains(it) || is_left_out(it);
    objects.filter(|it| !is_hidden(it)).collect()
}

/// The shown objects that have nothing to do with the selected ones.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `session` - What the user chose.
/// * `selected` - The selected ones.
fn others(world: WorldView, session: &ResourceMap, selected: &[Entity]) -> Vec<Entity> {
    let above = selected.iter().flat_map(|it| ancestors(world, *it));
    let kept: HashSet<_> = above.chain(selected.iter().copied()).collect();
    let is_below = |it: Entity| ancestors(world, it).any(|above| selected.contains(&above));
    let mut others = shown_objects(world, session);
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
pub fn run_on_objects(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling, action: ObjectAction) {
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
            let pointer = mouse(ui.ctx()).unwrap_or(ctx.view.rect.center());
            state.object_drag = ObjectDrag::start(ctx, kind, pointer);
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
                ctx.commands.act(&MoveObjects {
                    objects,
                    parent,
                    ..MoveObjects::default()
                });
            }
        }
        ObjectAction::Detach => ctx.commands.act(&MoveObjects {
            objects: selected,
            parent: None,
            takes_apart: true,
        }),
        ObjectAction::Group => ctx.commands.act(&MakeGroup { objects: selected }),
        ObjectAction::Hide => ctx.commands.act(&ShowObjects {
            objects: selected,
            is_visible: None,
        }),
        ObjectAction::HideOthers => {
            let objects = others(ctx.world, ctx.session, &selected);
            if !objects.is_empty() {
                ctx.commands.act(&ShowObjects {
                    objects,
                    is_visible: Some(false),
                });
            }
        }
        ObjectAction::ShowAll => show_all(ctx),
        ObjectAction::SelectAll => ctx
            .selection
            .select_all(shown_objects(ctx.world, ctx.session)),
        ObjectAction::SelectNothing => ctx.selection.clear(),
        ObjectAction::SelectOthers => {
            let mut others = shown_objects(ctx.world, ctx.session);
            others.retain(|it| !selected.contains(it));
            ctx.selection.select_all(others);
        }
        ObjectAction::Add => Popup::open_id(ui.ctx(), add_window()),
        ObjectAction::Copy => {
            let names: Vec<_> = selected.iter().map(|it| name(ctx.world, *it)).collect();
            ui.copy_text(names.join("\n"));
            ctx.commands.act(&KeepCopies { objects: selected });
        }
        ObjectAction::Paste => ctx.commands.act(&PasteCopies {}),
        ObjectAction::ChangeLayer => layers::open(ui),
        ObjectAction::See(asked) => ctx.session.insert(asked),
    }
}

/// Shows again every object that is hidden, and selects them.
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
        ctx.selection.select_all(objects.clone());
        ctx.commands.act(&ShowObjects {
            objects,
            is_visible: Some(true),
        });
    }
}
