//! The buttons of the workspace, at the top of the window.

use crate::edit_mode::DOMAINS;
use crate::keys;
use crate::mesh_actions::{Parts, SetMode};
use crate::objects;
use crate::state::Modeling;
use crate::tool::{TOGGLE, toggle_editing};
use edit_mesh_types::Domain;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, tool_toggle, tr};
use editor_api::{ActionContext, ToolbarPart};
use modeling_editor_types::MODELING;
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
                toggle_editing(&state, ctx.world, ctx.commands, main);
            }
        }
        if edited.is_some() {
            elements(ui, ctx, &state);
        }
        let cursor = tool_toggle(ui, Icon::Gizmo, tr("3D cursor"), state.places_cursor);
        let help = tr("3D cursor: click to place it, or Shift and a right click");
        if cursor.on_hover_text(help).clicked() {
            state.places_cursor = !state.places_cursor;
        }
        ctx.session.insert(state);
        let settings = ctx.session.get_or_default::<ToolSettings>();
        let snaps = tool_toggle(ui, Icon::Magnet, tr("Snap"), settings.is_snapping);
        if snaps.on_hover_text(tr("Snap: move by steps")).clicked() {
            settings.is_snapping = !settings.is_snapping;
        }
    }
}

/// The buttons that choose what the user selects in a mesh, and whether they see
/// through it.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the toolbar can read and change.
/// * `state` - What the user is doing.
fn elements(ui: &mut Ui, ctx: &mut ActionContext, state: &Modeling) {
    for (key, domain) in DOMAINS {
        let (icon, name) = match domain {
            Domain::Vertex => (Icon::Vertex, tr("Select vertices")),
            Domain::Edge => (Icon::Edge, tr("Select edges")),
            Domain::Face | Domain::Corner => (Icon::Face, tr("Select faces")),
        };
        let help = format!("{name} ({})", key.symbol_or_name());
        let button = tool_toggle(ui, icon, name, state.selects == domain);
        if button.on_hover_text(help).clicked() && !state.is_busy() {
            ctx.commands.act(&SetMode {
                parts: Some(Parts::of(domain)),
                ..SetMode::default()
            });
        }
    }
    let name = tr("See through the mesh");
    let button = tool_toggle(ui, Icon::SeeThrough, name, state.sees_through);
    if button.on_hover_text(name).clicked() {
        ctx.commands.act(&SetMode {
            sees_through: Some(!state.sees_through),
            ..SetMode::default()
        });
    }
}
