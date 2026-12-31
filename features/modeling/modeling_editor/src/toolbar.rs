//! The buttons of the workspace, at the top of the window.

use crate::edit_mode::DOMAINS;
use crate::keys;
use crate::mesh_actions::{Parts, SetMode};
use crate::objects;
use crate::state::Modeling;
use crate::tool::{TOGGLE, toggle_editing};
use edit_mesh_types::Domain;
use editor_api::egui::{Response, Ui};
use editor_api::ui_kit::{Icon, ToolLine, tr};
use editor_api::{ActionContext, ToolbarPart};
use modeling_editor_types::MODELING;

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
        let state = ctx.session.remove::<Modeling>().unwrap_or_default();
        let is_editing = state.edited(ctx.world, main).is_some();
        let main = main.filter(|main| objects::can_edit(ctx.world, *main));
        let mut asked = None;
        let object = ToolLine::new(Icon::Cube, tr("Object"))
            .on(!is_editing)
            .exclusive();
        let width = object.width(ui);
        let button = object.show(ui, width);
        if button.on_hover_text(tr("Move whole objects")).clicked() && is_editing {
            asked = Some(Asked::Swap);
        }
        ui.add_enabled_ui(main.is_some() || is_editing, |ui| {
            if swap_button(ui).clicked() {
                asked = Some(Asked::Swap);
            }
            asked = elements(ui, is_editing.then_some(state.selects)).or(asked.take());
        });
        if let (Some(asked), Some(main), false) = (asked, main, state.is_busy()) {
            let is_swap = matches!(asked, Asked::Swap);
            if is_swap || !is_editing {
                toggle_editing(&state, ctx.world, ctx.commands, main);
            }
            if let Asked::Elements(domain) = asked {
                ctx.commands.act(&SetMode {
                    parts: Some(Parts::of(domain)),
                    ..SetMode::default()
                });
            }
        }
        ctx.session.insert(state);
    }
}

/// What the user clicked.
enum Asked {
    /// To go from the object to its mesh, or back.
    Swap,
    /// To change these elements of the mesh.
    Elements(Domain),
}

/// The button that goes from the object to its mesh, with the key that does it.
///
/// # Arguments
///
/// * `ui` - The toolbar.
fn swap_button(ui: &mut Ui) -> Response {
    let name = tr("Go from the object to its mesh, and back");
    let keys = keys::name(ui, &[TOGGLE]);
    let line = ToolLine::new(Icon::Swap, &keys);
    let width = line.width(ui);
    line.show(ui, width).on_hover_text(name)
}

/// The buttons that choose what the user changes in a mesh. Returns what they clicked.
///
/// # Arguments
///
/// * `ui` - Where to draw them.
/// * `selects` - What they change now. `None` for whole objects.
fn elements(ui: &mut Ui, selects: Option<Domain>) -> Option<Asked> {
    let mut asked = None;
    for (key, domain) in DOMAINS {
        let (icon, name, help) = match domain {
            Domain::Vertex => (
                Icon::Vertex,
                tr("Vertices"),
                tr("Change the points of the mesh"),
            ),
            Domain::Edge => (Icon::Edge, tr("Edges"), tr("Change the edges of the mesh")),
            Domain::Face | Domain::Corner => {
                (Icon::Face, tr("Faces"), tr("Change the faces of the mesh"))
            }
        };
        let is_on = selects == Some(domain);
        let line = ToolLine::new(icon, name)
            .on(is_on)
            .exclusive()
            .keys(key.symbol_or_name());
        let width = line.width(ui);
        if line.show(ui, width).on_hover_text(help).clicked() && !is_on {
            asked = Some(Asked::Elements(domain));
        }
    }
    asked
}
