//! What changes a whole sculpture at once: its mask, its groups of faces, its colors, and what is put away.

mod colors;
mod fair;
mod groups;
mod mask;
mod pivot;
mod remake;
mod shared;
mod spread;
mod take;
mod visible;
mod web;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use sculpt_editor_types::{
    SculptCommand, SculptCommands, SculptPivotKind, SculptPivots, SculptRemakes, SculptSpread,
    SculptSpreads,
};

#[derive(Default)]
struct SculptCommandsEditor;

export_editor_plugin!(SculptCommandsEditor);

impl EditorPlugin for SculptCommandsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("sculpt_commands_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        for command in commands() {
            registrar.provide::<SculptCommands>(Box::new(command));
        }
        for pivot in pivots() {
            registrar.provide::<SculptPivots>(Box::new(pivot));
        }
        for remake in remake::ALL {
            registrar.provide::<SculptRemakes>(Box::new(remake));
        }
        for spread in spreads() {
            registrar.provide::<SculptSpreads>(Box::new(spread));
        }
    }
}

/// Every place where the pivot can be.
pub fn pivots() -> impl Iterator<Item = SculptPivotKind> {
    pivot::ALL.into_iter()
}

/// Everything that grows from a place, in the order of the menu.
pub fn spreads() -> impl Iterator<Item = SculptSpread> {
    spread::ALL.into_iter()
}

/// Every command, in the order of the menus.
pub fn commands() -> impl Iterator<Item = SculptCommand> {
    let all = visible::ALL
        .into_iter()
        .chain(mask::ALL)
        .chain(take::OF_MASK)
        .chain(groups::ALL)
        .chain(take::OF_GROUP)
        .chain(colors::ALL);
    (0..)
        .zip(all)
        .map(|(order, command)| SculptCommand { order, ..command })
}
