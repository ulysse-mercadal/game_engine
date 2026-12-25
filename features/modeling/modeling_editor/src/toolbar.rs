//! The buttons of the workspace, at the top of the window.

use crate::edit_mode::{DOMAINS, select_elements};
use crate::keys;
use crate::menus::entries;
use crate::object_mode::OBJECT_ENTRIES;
use crate::objects;
use crate::operations::{choices, menus};
use crate::state::{Edited, Modeling};
use crate::tool::{TOGGLE, toggle_editing};
use edit_mesh_types::Domain;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Button, ButtonKind, Entry, Icon, menu, tool_toggle, tr};
use editor_api::{ActionContext, ToolbarPart};
use modeling_editor_types::{MODELING, menus as known_menus};
use scene_editor_types::ToolSettings;

/// What the user changes: objects, or the vertices, edges or faces of a mesh.
pub struct EditModes;

impl ToolbarPart for EditModes {
    fn order(&self) -> i32 {
        0
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let main = ctx.selection.main();
        let mut state = ctx.session.remove::<Modeling>().unwrap_or_default();
        let edited = state.edited(ctx.world, main);
        if let Some(main) = main.filter(|main| objects::can_edit(ctx.world, *main)) {
            let name = tr("Edit the mesh");
            let help = format!("{name} ({})", keys::name(ui, &[TOGGLE]));
            let button = tool_toggle(ui, Icon::Mesh, name, edited.is_some());
            if button.on_hover_text(help).clicked() && !state.is_busy() {
                toggle_editing(&mut state, ctx.world, ctx.commands, main);
            }
        }
        if let Some(edited) = edited {
            elements(ui, ctx, &mut state, &edited);
        }
        ctx.session.insert(state);
        let settings = ctx.session.get_or_default::<ToolSettings>();
        let snaps = tool_toggle(ui, Icon::Magnet, tr("Snap"), settings.is_snapping);
        if snaps.on_hover_text(tr("Snap: move by steps")).clicked() {
            settings.is_snapping = !settings.is_snapping;
        }
    }
}

fn elements(ui: &mut Ui, ctx: &mut ActionContext, state: &mut Modeling, edited: &Edited) {
    for (key, domain) in DOMAINS {
        let (icon, name) = match domain {
            Domain::Vertex => (Icon::Vertex, tr("Select vertices")),
            Domain::Edge => (Icon::Edge, tr("Select edges")),
            Domain::Face | Domain::Corner => (Icon::Face, tr("Select faces")),
        };
        let help = format!("{name} ({})", key.symbol_or_name());
        let button = tool_toggle(ui, icon, name, state.selects == domain);
        if button.on_hover_text(help).clicked() && !state.is_busy() {
            select_elements(ctx.commands, state, Some(edited), domain);
        }
    }
    let name = tr("See through the mesh");
    let button = tool_toggle(ui, Icon::SeeThrough, name, state.sees_through);
    if button.on_hover_text(name).clicked() {
        state.sees_through = !state.sees_through;
    }
}

/// A button for each menu of operations.
pub struct OperationMenus;

impl ToolbarPart for OperationMenus {
    fn order(&self) -> i32 {
        100
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut ActionContext) {
        let state = ctx.session.get_or_default::<Modeling>();
        let is_editing = state.edited(ctx.world, ctx.selection.main()).is_some();
        let choices = choices(ctx.world, ctx.extensions).into_iter();
        let choices: Vec<_> = choices.filter(|it| it.is_for(state.selects)).collect();
        let is_shown = |id| is_editing || id == known_menus::ADD.id;
        for shown in menus(&choices).into_iter().filter(|it| is_shown(it.id)) {
            menu(&button(ui, tr(shown.label)), |ui| {
                if let Some(chosen) = entries(ui, &choices, shown.id) {
                    state.asked = Some(chosen);
                }
            });
        }
        if is_editing || ctx.selection.entities().is_empty() {
            return;
        }
        menu(&button(ui, tr("Object")), |ui| {
            for entry in &OBJECT_ENTRIES {
                let line = Entry::new(tr(entry.label)).icon(entry.icon);
                let line = line.shortcut(keys::name(ui, entry.shortcuts));
                if line.show(ui).clicked() {
                    state.asked_action = Some((entry.action, entry.label));
                }
            }
        });
    }
}

fn button(ui: &mut Ui, label: &str) -> editor_api::egui::Response {
    Button::new(label).kind(ButtonKind::Normal).show(ui)
}
