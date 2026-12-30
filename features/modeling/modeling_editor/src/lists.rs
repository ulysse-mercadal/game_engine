//! The lists of what the user can do, in the row over the view.

use crate::display::{LessonBeside, read_kept_lessons};
use crate::menus::{Line, entries, menus_of};
use crate::state::Modeling;
use edit_mesh_types::Domain;
use editor_api::PanelContext;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Entry, is_flyout_open, menu, tr};
use modeling_editor_types::{MODELING, MenuHeads, OperationMenu, menus};
use scene_editor_types::{ViewButton, action_list};

/// The lists for the mesh that the user edits, or for the objects.
pub struct ActionLists;

impl ViewButton for ActionLists {
    fn order(&self) -> i32 {
        10
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        read_kept_lessons(ui, ctx);
        ctx.session.insert(LessonBeside(is_flyout_open(ui.ctx())));
        let mut state = ctx.session.remove::<Modeling>().unwrap_or_default();
        let edited = state.edited(ctx.world, ctx.selection.main());
        let asked = match edited {
            Some(_) => mesh_lists(ui, ctx, state.selects),
            None => object_lists(ui, ctx),
        };
        state.asked = asked.or(state.asked.take());
        ctx.session.insert(state);
    }
}

/// The lists for a mesh. Those of the elements that the user does not select stay, for the row not to move.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `ctx` - What the lists can read and change.
/// * `selects` - The kind of the elements that the user selects.
fn mesh_lists(ui: &mut Ui, ctx: &mut PanelContext, selects: Domain) -> Option<Line> {
    let mut lines = Line::of_mesh(ctx.world, ctx.extensions, selects);
    lines.retain(|line| !line.is_in(&menus::ADD));
    lists_of(ui, ctx, &lines)
}

/// The lists for objects.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `ctx` - What the lists can read and change.
fn object_lists(ui: &mut Ui, ctx: &mut PanelContext) -> Option<Line> {
    lists_of(ui, ctx, &Line::of_objects(ctx.extensions))
}

/// A list for each menu that is not in another one.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `ctx` - What the lists can read and change.
/// * `lines` - What is in the menus.
fn lists_of(ui: &mut Ui, ctx: &mut PanelContext, lines: &[Line]) -> Option<Line> {
    let mut asked = None;
    for shown in menus_of(lines).into_iter().filter(|it| it.inside.is_none()) {
        let chosen = list(ui, ctx, shown, |ui| entries(ui, lines, shown.id));
        asked = asked.or(chosen);
    }
    asked
}

/// A button that opens a list: what plugins put at the top, then its lines.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `ctx` - What the list can read and change.
/// * `shown` - The menu of the list.
/// * `lines` - Draws the lines, and returns the one that the user clicks.
fn list(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    shown: &OperationMenu,
    lines: impl FnOnce(&mut Ui) -> Option<Line>,
) -> Option<Line> {
    let mut asked = None;
    menu(&action_list(ui, tr(shown.label)), |ui| {
        for head in ctx.extensions.get::<MenuHeads>() {
            head.call(|head| {
                if head.menu().id == shown.id {
                    head.ui(ui, ctx);
                    Entry::separator(ui);
                }
            });
        }
        asked = lines(ui);
    });
    asked
}
