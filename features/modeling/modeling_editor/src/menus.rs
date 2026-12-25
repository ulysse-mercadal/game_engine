//! The menus of the operations, in the view and in the bar.

use crate::keys;
use crate::operations::Choice;
use edit_mesh_types::Domain;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Entry, tr};
use modeling_editor_types::menus;

/// Shows the lines of a menu, and returns the one that the user clicks.
pub fn entries(ui: &mut Ui, choices: &[Choice], menu: &str) -> Option<Choice> {
    let mut chosen = None;
    let is_inside = |choice: &&Choice| choice.entry.menu.is_some_and(|it| it.id == menu);
    for choice in choices.iter().filter(is_inside) {
        let shortcut = keys::name(ui, &choice.entry.shortcuts);
        let mut entry = Entry::new(tr(choice.entry.label)).shortcut(shortcut);
        if let Some(icon) = choice.entry.icon {
            entry = entry.icon(icon);
        }
        if entry.show(ui).clicked() {
            chosen = Some(choice.clone());
        }
    }
    chosen
}

/// The menu of the right button of the mouse, for what the user selects.
pub fn context_menu_id(selects: Domain) -> &'static str {
    match selects {
        Domain::Vertex => menus::VERTEX.id,
        Domain::Edge => menus::EDGE.id,
        Domain::Face | Domain::Corner => menus::FACE.id,
    }
}
