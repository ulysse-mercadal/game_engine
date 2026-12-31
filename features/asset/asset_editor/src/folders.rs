//! The folders of the project, as a tree or as a list when there is less room.

use asset_editor_types::{Listing, name_of};
use editor_api::egui::collapsing_header::CollapsingState;
use editor_api::egui::{Id, ScrollArea, Ui};
use editor_api::ui_kit::{Icon, TreeRow, choice, tr};

/// Name of the folder of the assets.
pub const ROOT: &str = "assets";

/// Shows every folder, and lets the user change the current one.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `listing` - The folders.
/// * `current` - The path of the current folder.
pub fn tree(ui: &mut Ui, listing: &Listing, current: &mut String) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let scroll = ScrollArea::vertical().id_salt("folders");
    scroll.auto_shrink(false).show(ui, |ui| {
        folder(ui, listing, "", 0, current);
    });
}

/// Draws a folder and those that are in it.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `listing` - The folders.
/// * `path` - The folder to draw.
/// * `depth` - How many folders it is in.
/// * `current` - The path of the current folder.
fn folder(ui: &mut Ui, listing: &Listing, path: &str, depth: usize, current: &mut String) {
    let children = listing.folders_in(path);
    let id = Id::unique(("asset folder", path));
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, depth == 0);
    let label = if path.is_empty() { ROOT } else { name_of(path) };
    let row = TreeRow {
        depth,
        icon: Icon::Folder,
        label,
        is_open: (!children.is_empty()).then(|| state.is_open()),
        is_selected: current == path,
        is_hovered: false,
        is_target: false,
        is_dimmed: false,
        is_visible: None,
    };
    let response = row.show(ui, id.with("row"));
    if response.is_toggled || response.row.double_clicked() {
        state.toggle(ui);
    } else if response.row.clicked() {
        path.clone_into(current);
    }
    if state.is_open() {
        for child in children {
            folder(ui, listing, child, depth + 1, current);
        }
    }
    state.store(ui.ctx());
}

/// Shows every folder as a list of choices, and lets the user change the current one. The folder
/// of the assets ends with a `/`, since another one inside can have the same name.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `listing` - The folders.
/// * `current` - The path of the current folder.
pub fn list(ui: &mut Ui, listing: &Listing, current: &mut String) {
    let folders = std::iter::once("").chain(listing.folders.iter().map(String::as_str));
    let folders: Vec<_> = folders.collect();
    let root = format!("{ROOT}/");
    let shown = folders.iter().map(|path| match *path {
        "" => root.as_str(),
        path => path,
    });
    let shown: Vec<_> = shown.collect();
    let position = folders.iter().position(|path| path == current);
    let position = position.unwrap_or(0);
    if let Some(chosen) = choice(ui, tr("Folder"), Some(shown[position]), &shown) {
        folders[chosen].clone_into(current);
    }
}
