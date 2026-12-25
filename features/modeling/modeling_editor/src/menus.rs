//! The menus of the operations.

use crate::keys;
use crate::operations::{Choice, menus as menus_of};
use edit_mesh_types::Domain;
use editor_api::egui::{Align, Layout, Rect, Response, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Button, Entry, menu, size, tr};
use modeling_editor_types::{OperationMenu, menus};

/// The room that the axes of the view take on the right.
const AXES: f32 = 80.0;

/// Buttons over the image, below those of the view. They go to the next line when the view is
/// narrow.
///
/// # Arguments
///
/// * `ui` - The one of the view.
/// * `view` - Where the image is.
pub fn bar(ui: &mut Ui, view: Rect) -> Ui {
    let space = vec2(view.width() - 20.0 - AXES, size::FIELD);
    let place = Rect::from_min_size(view.min + vec2(10.0, 46.0), space);
    let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
    let mut bar = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
    bar.spacing_mut().item_spacing = vec2(4.0, 4.0);
    bar
}

/// A button of the bar.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `label` - What it says, in English.
pub fn button(ui: &mut Ui, label: &str) -> Response {
    Button::new(tr(label)).show(ui)
}

/// A button for each menu of some operations. Returns the operation that the user
/// clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `choices` - The operations.
pub fn buttons(ui: &mut Ui, choices: &[Choice]) -> Option<Choice> {
    let mut chosen = None;
    let menus = menus_of(choices).into_iter();
    for shown in menus.filter(|menu| menu.inside.is_none()) {
        menu(&button(ui, shown.label), |ui| {
            chosen = entries(ui, choices, shown.id).or(chosen.take());
        });
    }
    chosen
}

/// Shows the lines of a menu, then the menus that are in it, and returns the one that the user clicks.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `choices` - The operations.
/// * `menu` - The id of the menu.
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
    let menus = menus_of(choices).into_iter();
    let is_below = |it: &&OperationMenu| it.inside.is_some_and(|above| above.id == menu);
    for below in menus.filter(is_below) {
        Entry::new(tr(below.label)).show_menu(ui, |ui| {
            chosen = entries(ui, choices, below.id).or(chosen.take());
        });
    }
    chosen
}

/// The menu of the right button of the mouse, for what the user selects.
///
/// # Arguments
///
/// * `selects` - The kind of the elements that they select.
pub fn context_menu_id(selects: Domain) -> &'static str {
    match selects {
        Domain::Vertex => menus::VERTEX.id,
        Domain::Edge => menus::EDGE.id,
        Domain::Face | Domain::Corner => menus::FACE.id,
    }
}
