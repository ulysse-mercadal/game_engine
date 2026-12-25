//! The lists that open over the keys.

use crate::edit::KeyChange;
use crate::keyboard::{Do, KeyMenu, shortcut_text};
use animation_types::{Easing, Extrapolation, HandleKind, Interpolations};
use editor_api::WorldView;
use editor_api::egui::{Id, Pos2, Ui};
use editor_api::ui_kit::{Entry, Icon, menu_at, tr};
use engine_api::Extensions;

/// Draws a menu of the keys. Returns whether it is still open.
///
/// # Arguments
///
/// * `ui` - Any part of the panel.
/// * `id` - What tells it from the other menus.
/// * `place` - Where it opens.
/// * `menu` - Which one it is.
/// * `world` - The scene.
/// * `chosen` - What the user clicks, once they do.
pub fn show(
    ui: &Ui,
    id: Id,
    place: Pos2,
    menu: KeyMenu,
    world: WorldView,
    chosen: &mut Option<Do>,
) -> bool {
    menu_at(ui, id, place, |ui| match menu {
        KeyMenu::Everything => everything(ui, chosen),
        KeyMenu::Interpolation => interpolation(ui, world, chosen),
        KeyMenu::Easing => {
            let change = |easing| Do::Change(KeyChange::Easing(easing));
            list(ui, &EASINGS, change, chosen);
        }
        KeyMenu::Handles => {
            let change = |kind| Do::Change(KeyChange::Handles(kind));
            list(ui, &HANDLES, change, chosen);
        }
        KeyMenu::Extrapolation => list(ui, &EXTRAPOLATIONS, Do::Extrapolate, chosen),
    })
}

pub const HANDLES: [(&str, HandleKind); 5] = [
    ("Free", HandleKind::Free),
    ("Aligned", HandleKind::Aligned),
    ("Vector", HandleKind::Vector),
    ("Automatic", HandleKind::Auto),
    ("Auto clamped", HandleKind::AutoClamped),
];

pub const EASINGS: [(&str, Easing); 4] = [
    ("Automatic", Easing::Auto),
    ("At the start", Easing::In),
    ("At the end", Easing::Out),
    ("At both ends", Easing::InOut),
];

pub const EXTRAPOLATIONS: [(&str, Extrapolation); 2] = [
    ("Constant", Extrapolation::Constant),
    ("Linear", Extrapolation::Linear),
];

/// What can be done with keys. Some lines open another menu.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `chosen` - What the user clicks, once they do.
fn everything(ui: &mut Ui, chosen: &mut Option<Do>) {
    let open = Do::Open;
    let groups = [
        vec![
            (Do::Insert, tr("Insert keys"), Some(Icon::Add)),
            (Do::Duplicate, tr("Duplicate keys"), Some(Icon::Duplicate)),
            (Do::Copy, tr("Copy keys"), None),
            (Do::Paste, tr("Paste keys"), None),
            (Do::Delete, tr("Delete keys"), Some(Icon::Delete)),
        ],
        vec![
            (Do::Move, tr("Move keys"), Some(Icon::Move)),
            (Do::Scale, tr("Scale keys"), Some(Icon::Scale)),
        ],
        vec![
            (open(KeyMenu::Interpolation), tr("Interpolation…"), None),
            (open(KeyMenu::Easing), tr("Easing…"), None),
            (open(KeyMenu::Handles), tr("Type of handles…"), None),
            (open(KeyMenu::Extrapolation), tr("Extrapolation…"), None),
        ],
        vec![
            (Do::SelectAll, tr("Select all keys"), None),
            (Do::SelectNone, tr("Select none"), None),
            (Do::Invert, tr("Invert the selection"), None),
        ],
        vec![
            (Do::ViewAll, tr("Show all keys"), None),
            (Do::ViewSelected, tr("Show the selected keys"), None),
        ],
    ];
    for (index, group) in groups.into_iter().enumerate() {
        if index > 0 {
            Entry::separator(ui);
        }
        for (action, label, icon) in group {
            let mut entry = Entry::new(label).shortcut(shortcut_text(ui, &action));
            if let Some(icon) = icon {
                entry = entry.icon(icon);
            }
            if entry.show(ui).clicked() {
                *chosen = Some(action);
            }
        }
    }
}

/// The interpolations that plugins brought, those of a group together.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `world` - The scene.
/// * `chosen` - What the user clicks, once they do.
fn interpolation(ui: &mut Ui, world: WorldView, chosen: &mut Option<Do>) {
    let mut last = None;
    for (id, label, group) in interpolations(world) {
        if last.replace(group).is_some_and(|last| last != group) {
            Entry::separator(ui);
        }
        if Entry::new(tr(label)).show(ui).clicked() {
            *chosen = Some(Do::Change(KeyChange::Interpolation(id.to_owned())));
        }
    }
}

/// The id, the label and the group of every interpolation, in the order of the menus.
///
/// # Arguments
///
/// * `world` - The scene.
pub fn interpolations(world: WorldView) -> Vec<(&'static str, &'static str, &'static str)> {
    let Some(extensions) = world.resource::<Extensions>() else {
        return Vec::new();
    };
    let all = extensions.get::<Interpolations>();
    let all = all.filter_map(|it| it.call(|it| (it.order(), it.id(), it.label(), it.group())));
    let mut all: Vec<_> = all.collect();
    all.sort_by_key(|(order, ..)| *order);
    let all = all.into_iter();
    all.map(|(_, id, label, group)| (id, label, group))
        .collect()
}

/// A line for each value.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `all` - The names of the values in English, and the values.
/// * `action` - What a value does.
/// * `chosen` - What the user clicks, once they do.
fn list<T: Copy>(
    ui: &mut Ui,
    all: &[(&str, T)],
    action: impl Fn(T) -> Do,
    chosen: &mut Option<Do>,
) {
    for (label, value) in all {
        if Entry::new(tr(label)).show(ui).clicked() {
            *chosen = Some(action(*value));
        }
    }
}
