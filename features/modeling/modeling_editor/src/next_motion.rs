//! Goes from a motion to another one with a key, without ending the gesture.

use crate::edit_mode::start;
use crate::handle::following_mouse;
use crate::keys::is_pressed;
use crate::object_drag::Kind;
use crate::object_entries::{OBJECT_ENTRIES, ObjectAction};
use crate::object_mode::run_on_objects;
use crate::operations::choices;
use crate::state::Modeling;
use editor_api::egui::Ui;
use modeling_editor_types::HeldAxis;
use scene_editor_types::ToolContext;

/// A motion that starts from where the elements were before another one, held to the same axis.
pub struct NextMotion {
    operation: &'static str,
    limit: Option<HeldAxis>,
    /// The user changes a mesh, instead of the objects.
    is_of_mesh: bool,
}

/// Ends the motion that goes on if the user presses the key of another one: to move, to turn or to resize.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
pub fn read_keys(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling) {
    if let Some(next) = next_of_objects(ui, state)
        && let Some(drag) = state.object_drag.take()
    {
        drag.give_up(ctx);
        state.next_motion = Some(next);
    }
    if let Some(next) = next_of_mesh(ui, ctx, state)
        && let Some(drag) = state.drag.take()
    {
        drag.make_way(ctx);
        state.next_motion = Some(next);
    }
}

/// The motion of objects whose key is pressed. `None` if there is none.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `state` - What the user is doing.
fn next_of_objects(ui: &Ui, state: &Modeling) -> Option<NextMotion> {
    let drag = state.object_drag.as_ref()?;
    let kinds = OBJECT_ENTRIES
        .iter()
        .filter_map(|entry| match entry.action {
            ObjectAction::Follow(kind) => Some((kind, entry.shortcuts)),
            _ => None,
        });
    let mut kinds = kinds.filter(|_| !drag.motion().is_held());
    let (kind, _) = kinds.find(|(kind, keys)| *kind != drag.kind() && is_pressed(ui, keys))?;
    Some(NextMotion {
        operation: kind.operation(),
        limit: drag.motion().limit(),
        is_of_mesh: false,
    })
}

/// The motion of elements whose key is pressed. `None` if there is none.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
fn next_of_mesh(ui: &Ui, ctx: &ToolContext, state: &Modeling) -> Option<NextMotion> {
    let drag = state
        .drag
        .as_ref()
        .filter(|drag| drag.can_turn_into_motion(ctx.world))?;
    let current = drag.choice().look.id();
    let choices = choices(ctx.world, ctx.extensions).into_iter();
    let mut motions = choices.filter(|choice| Kind::of(choice.look.id()).is_some());
    let next = motions
        .find(|choice| choice.look.id() != current && is_pressed(ui, &choice.entry.shortcuts))?;
    Some(NextMotion {
        operation: next.look.id(),
        limit: drag.motion().limit(),
        is_of_mesh: true,
    })
}

/// Starts the motion that the user asked for in the last frame. Returns whether there is one.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
pub fn start_next(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling) -> bool {
    let Some(next) = state.next_motion.take() else {
        return false;
    };
    match state.edited(ctx.world, ctx.selection.main()) {
        Some(edited) if next.is_of_mesh => {
            if let Some(choice) = following_mouse(ctx, next.operation) {
                start(ui, ctx, state, &edited, choice);
            }
        }
        None if !next.is_of_mesh => start_on_objects(ui, ctx, state, &next),
        _ => {}
    }
    state.drag = state.drag.take().map(|drag| drag.held_to(next.limit));
    true
}

/// The same, for objects. They only grow along their own axes.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `next` - The motion.
fn start_on_objects(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling, next: &NextMotion) {
    let kind = Kind::of(next.operation);
    let limit = next.limit.map(|limit| HeldAxis {
        is_local: limit.is_local || kind == Some(Kind::Resize),
        ..limit
    });
    let action = kind.map(ObjectAction::Follow);
    let mut entries = OBJECT_ENTRIES.iter();
    if let Some(entry) = entries.find(|entry| Some(entry.action) == action) {
        run_on_objects(ui, ctx, state, entry.action, entry.label);
    }
    let drag = state.object_drag.take();
    state.object_drag = drag.map(|drag| drag.held_to(limit));
}
