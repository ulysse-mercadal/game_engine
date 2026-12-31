//! The handles that the tools of plugins show: they start the same operations as the keys.

use crate::edit_mode::start;
use crate::keys::pressed_at;
use crate::object_drag::{Kind, ObjectDrag};
use crate::object_entries::{OBJECT_ENTRIES, ObjectAction};
use crate::operations::{Choice, choices};
use crate::state::{Edited, Modeling};
use editor_api::egui::Ui;
use modeling_editor_types::{HeldTool, StartMotion, ToolChoices};
use scene_editor_types::ToolContext;

/// Starts what the handle that the user just pressed does, if there is one.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
/// * `edited` - The mesh that they change, if they do.
pub fn start_asked(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling, edited: Option<&Edited>) {
    let Some(asked) = ctx.session.remove::<StartMotion>() else {
        return;
    };
    if let Some(edited) = edited {
        let is_asked =
            |held: &&Choice| held.look.id() == asked.operation && held.entry.follows_mouse;
        let held = state.held_operation.as_ref().filter(is_asked).cloned();
        if let Some(choice) = held.or_else(|| of_held_tool(ctx, asked.operation)) {
            start(ui, ctx, state, edited, choice);
            let drag = state.drag.take().zip(pressed_at(ui));
            state.drag = drag.map(|(drag, at)| drag.held_by(&asked, at, ctx.projection));
        }
        return;
    }
    let kind = Kind::of(asked.operation);
    let mut entries = OBJECT_ENTRIES.iter();
    let entry = entries.find(|entry| kind.map(ObjectAction::Follow) == Some(entry.action));
    let pointer = ui.input(|input| input.pointer.latest_pos());
    if let Some(((kind, entry), pointer)) = kind.zip(entry).zip(pointer) {
        let drag = ObjectDrag::start(ctx, kind, entry.label, pointer);
        state.object_drag = drag.map(|drag| drag.held_by(&asked));
    }
}

/// An operation that follows the mouse, with what the user chose for the tool that they hold. `None` if there is
/// none with this id.
///
/// # Arguments
///
/// * `ctx` - What the tool can read and change.
/// * `operation` - The id of the operation.
fn of_held_tool(ctx: &mut ToolContext, operation: &str) -> Option<Choice> {
    let choice = following_mouse(ctx, operation)?;
    let held = ctx.session.get_or_default::<HeldTool>().id;
    let choices = ctx.session.get_or_default::<ToolChoices>();
    Some(choice.with(choices.of(held.unwrap_or_default())))
}

/// An operation that follows the mouse. `None` if there is none with this id.
///
/// # Arguments
///
/// * `ctx` - What the tool can read and change.
/// * `operation` - The id of the operation.
pub fn following_mouse(ctx: &ToolContext, operation: &str) -> Option<Choice> {
    let mut choices = choices(ctx.world, ctx.extensions).into_iter();
    choices.find(|choice| choice.look.id() == operation && choice.entry.follows_mouse)
}
