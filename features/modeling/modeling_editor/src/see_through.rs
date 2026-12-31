//! The button over the view that shows the elements behind the mesh.

use crate::mesh_actions::SetMode;
use crate::state::Modeling;
use editor_api::PanelContext;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, tool_toggle, tr};
use modeling_editor_types::MODELING;
use scene_editor_types::ViewButton;

/// Lets the user see and select through the mesh that they edit.
pub struct SeeThroughToggle;

impl ViewButton for SeeThroughToggle {
    fn order(&self) -> i32 {
        20
    }

    fn workspace(&self) -> Option<&str> {
        Some(MODELING)
    }

    fn is_for_sight(&self) -> bool {
        true
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut PanelContext) {
        let state = ctx.session.get_or_default::<Modeling>();
        if state.edited(ctx.world, ctx.selection.main()).is_none() {
            return;
        }
        let sees_through = state.sees_through;
        let name = tr("See through the mesh");
        let button = tool_toggle(ui, Icon::SeeThrough, name, sees_through);
        if button.on_hover_text(name).clicked() {
            ctx.commands.act(&SetMode {
                sees_through: Some(!sees_through),
                ..SetMode::default()
            });
        }
    }
}
