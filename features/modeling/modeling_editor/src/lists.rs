//! The lists of what the user can do, in the row over the view.

use crate::display::read_kept_lessons;
use crate::keys;
use crate::menus::{Line, entries, menus_of};
use crate::object_mode::{OBJECT_ENTRIES, ObjectAction, ObjectEntry};
use crate::state::Modeling;
use edit_mesh_types::Domain;
use editor_api::PanelContext;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Entry, menu, tr};
use modeling_editor_types::{MODELING, MenuHeads, OperationMenu, WorkOn, menus};
use scene_editor_types::{ViewButton, action_list};

/// What the user clicked in a list. The tool of the workspace does it in the next frame.
pub enum Asked {
    Line(Line),
    /// What to do to the selected objects, and what the user reads for it.
    Object(ObjectAction, &'static str),
}

impl Asked {
    /// The line of a menu. `None` for something else.
    pub fn line(self) -> Option<Line> {
        match self {
            Self::Line(line) => Some(line),
            Self::Object(..) => None,
        }
    }
}

/// The menus of the elements, for the ones that the user selects.
const ELEMENTS: [&OperationMenu; 3] = [&menus::VERTEX, &menus::EDGE, &menus::FACE];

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

/// The lists for a mesh: what to select, what to do to the selected elements, and the rest.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `ctx` - What the lists can read and change.
/// * `selects` - The kind of the elements that the user selects.
fn mesh_lists(ui: &mut Ui, ctx: &mut PanelContext, selects: Domain) -> Option<Asked> {
    let mut lines = Line::of_mesh(ctx.world, ctx.extensions, selects);
    lines.retain(|line| !line.is_in(&menus::ADD));
    let own = elements_menu(selects);
    let mut asked = list(ui, ctx, &menus::SELECT, |ui| {
        entries(ui, &lines, menus::SELECT.id).map(Asked::Line)
    });
    let of_elements = list(ui, ctx, own, |ui| {
        let mut chosen = entries(ui, &lines, own.id);
        Entry::separator(ui);
        for other in ELEMENTS.iter().filter(|menu| menu.id != own.id) {
            Entry::new(tr(other.label)).show_menu(ui, |ui| {
                chosen = entries(ui, &lines, other.id).or(chosen.take());
            });
        }
        chosen.map(Asked::Line)
    });
    asked = asked.or(of_elements);
    let known = [&menus::SELECT, &menus::OBJECT].into_iter().chain(ELEMENTS);
    let known: Vec<_> = known.map(|menu| menu.id).collect();
    for other in lists_of(&lines, &known) {
        let chosen = list(ui, ctx, other, |ui| {
            entries(ui, &lines, other.id).map(Asked::Line)
        });
        asked = asked.or(chosen);
    }
    asked
}

/// The lists for objects: what to do to the selected ones, then the rest.
///
/// # Arguments
///
/// * `ui` - The row.
/// * `ctx` - What the lists can read and change.
fn object_lists(ui: &mut Ui, ctx: &mut PanelContext) -> Option<Asked> {
    let mut lines = Line::all(Vec::new(), ctx.extensions, WorkOn::Objects);
    lines.retain(|line| !line.is_in(&menus::ADD));
    let mut asked = None;
    if !ctx.selection.entities().is_empty() {
        asked = list(ui, ctx, &menus::OBJECT, |ui| {
            let own = object_entries(ui);
            own.or(entries(ui, &lines, menus::OBJECT.id).map(Asked::Line))
        });
    }
    let align = OperationMenu {
        label: "Align",
        ..menus::ALIGN
    };
    let aligned = list(ui, ctx, &align, |ui| {
        entries(ui, &lines, align.id).map(Asked::Line)
    });
    asked = asked.or(aligned);
    for other in lists_of(&lines, &[menus::OBJECT.id, menus::MESH.id]) {
        let chosen = list(ui, ctx, other, |ui| {
            entries(ui, &lines, other.id).map(Asked::Line)
        });
        asked = asked.or(chosen);
    }
    asked
}

/// What the user can do to objects in every workspace, except what the tools beside the view and the
/// menu "Edit" of the window do.
///
/// # Arguments
///
/// * `ui` - The list.
fn object_entries(ui: &mut Ui) -> Option<Asked> {
    let mut asked = None;
    let is_listed = |entry: &&ObjectEntry| matches!(entry.action, ObjectAction::DuplicateLinked);
    for entry in OBJECT_ENTRIES.iter().filter(is_listed) {
        let line = Entry::new(tr(entry.label)).icon(entry.icon);
        let line = line.shortcut(keys::name(ui, entry.shortcuts));
        if line.show(ui).clicked() {
            asked = Some(Asked::Object(entry.action, entry.label));
        }
    }
    asked
}

/// A button that opens a list: what it is for, what plugins put at the top, then its lines.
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
    lines: impl FnOnce(&mut Ui) -> Option<Asked>,
) -> Option<Asked> {
    let mut asked = None;
    menu(&action_list(ui, tr(shown.label)), |ui| {
        if !shown.purpose.is_empty() {
            Entry::title(ui, tr(shown.purpose));
        }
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

/// The menus that no other one has, except those that are already there.
///
/// # Arguments
///
/// * `lines` - What is in the menus.
/// * `known` - The ids of those that are there.
fn lists_of(lines: &[Line], known: &[&str]) -> Vec<&'static OperationMenu> {
    let mut menus = menus_of(lines);
    menus.retain(|menu| menu.inside.is_none() && !known.contains(&menu.id));
    menus
}

/// The menu of what the user selects, which is also the one of the right button of the mouse.
///
/// # Arguments
///
/// * `selects` - The kind of the elements that they select.
pub fn elements_menu(selects: Domain) -> &'static OperationMenu {
    match selects {
        Domain::Vertex => &menus::VERTEX,
        Domain::Edge => &menus::EDGE,
        Domain::Face | Domain::Corner => &menus::FACE,
    }
}
