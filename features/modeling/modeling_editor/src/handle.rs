//! The handles that the tools of plugins show: they start the same operations as the keys.

use crate::edit_mode::start;
use crate::object_drag::{Kind, ObjectDrag};
use crate::object_mode::{OBJECT_ENTRIES, ObjectAction};
use crate::operations::choices;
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
        let mut choices = choices(ctx.world, ctx.extensions).into_iter();
        let choice = choices
            .find(|choice| choice.look.id() == asked.operation && choice.entry.follows_mouse);
        if let Some(choice) = choice {
            let held = ctx
                .session
                .get_or_default::<HeldTool>()
                .id
                .unwrap_or_default();
            let choices = ctx.session.get_or_default::<ToolChoices>();
            let choice = choice.with(choices.of(held));
            start(ui, ctx, state, edited, choice);
            let pressed = ui.input(|input| input.pointer.press_origin());
            let drag = state.drag.take().zip(pressed);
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
