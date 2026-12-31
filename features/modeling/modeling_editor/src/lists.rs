//! The lists of what the user can do, in the row over the view.

use crate::display::{LessonBeside, read_kept_lessons};
use crate::held_tool::Tool;
use crate::keys;
use crate::menu_layout::SIGHT;
use crate::menus::{Line, entries, entries_of, menus_of};
use crate::mesh_actions::SetMode;
use crate::object_entries::object_lines;
use crate::state::Modeling;
use crate::view_keys::SEE_THROUGH;
use edit_mesh_types::Domain;
use editor_api::PanelContext;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Entry, Icon, is_flyout_open, menu, tr};
use modeling_editor_types::{MODELING, OperationMenu, WorkOn, menus};
use scene_editor_types::{ToolView, ViewButton, ViewDisplay, action_list};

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
    leave_out_tools(&mut lines, ctx, WorkOn::Mesh);
    lists_of(ui, &lines)
}

/// The lists for objects.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `ctx` - What the lists can read and change.
fn object_lists(ui: &mut Ui, ctx: &mut PanelContext) -> Option<Line> {
    let mut lines = object_lines(&ToolView::of(ctx));
    leave_out_tools(&mut lines, ctx, WorkOn::Objects);
    lists_of(ui, &lines)
}

/// Removes the lines that do the same as a tool of the column beside the view, for the user not to have them twice.
///
/// # Arguments
///
/// * `lines` - The lines.
/// * `ctx` - What brings the tools.
/// * `work_on` - What the user changes.
fn leave_out_tools(lines: &mut Vec<Line>, ctx: &PanelContext, work_on: WorkOn) {
    let tools = Tool::all(ctx.world, ctx.extensions, work_on);
    lines.retain(|line| !tools.iter().any(|tool| tool.does(line)));
}

/// A list for each menu that is not in another one.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `lines` - What is in the menus.
fn lists_of(ui: &mut Ui, lines: &[Line]) -> Option<Line> {
    let mut asked = None;
    for shown in menus_of(lines).into_iter().filter(|it| it.inside.is_none()) {
        let chosen = list(ui, shown, |ui| entries(ui, lines, shown.id));
        asked = asked.or(chosen);
    }
    asked
}

/// A button that opens a list.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `shown` - The menu of the list.
/// * `lines` - Draws the lines, and returns the one that the user clicks.
fn list(
    ui: &mut Ui,
    shown: &OperationMenu,
    lines: impl FnOnce(&mut Ui) -> Option<Line>,
) -> Option<Line> {
    let mut asked = None;
    menu(&action_list(ui, tr(shown.label)), |ui| {
        asked = lines(ui);
    });
    asked
}

/// What hides a part of the scene or of the mesh, at the end of the menu of the view.
pub struct SightEntries;

impl ViewDisplay for SightEntries {
    fn order(&self) -> i32 {
        10
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let state = ctx.session.get_or_default::<Modeling>();
        let (selects, sees_through) = (state.selects, state.sees_through);
        let edited = state.edited(ctx.world, ctx.selection.main());
        let lines = match edited {
            Some(_) => {
                let keys = keys::name(ui, &[SEE_THROUGH]);
                let entry = Entry::new(tr("See through the mesh")).icon(Icon::SeeThrough);
                if entry.shortcut(keys).toggle(sees_through).show(ui).clicked() {
                    ctx.commands.act(&SetMode {
                        sees_through: Some(!sees_through),
                        ..SetMode::default()
                    });
                }
                Line::of_mesh(ctx.world, ctx.extensions, selects)
            }
            None => object_lines(&ToolView::of(ctx)),
        };
        Entry::separator(ui);
        if let Some(asked) = entries_of(ui, &lines, SIGHT) {
            ctx.session.get_or_default::<Modeling>().asked = Some(asked);
        }
    }
}
