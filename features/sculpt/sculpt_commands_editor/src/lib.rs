//! What changes a whole sculpture at once: its mask, its groups of faces, and what is put away.

mod groups;
mod mask;
mod shared;
mod take;
mod visible;

use editor_api::ui_kit::Language;
use editor_api::{EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use sculpt_editor_types::{SculptCommand, SculptCommands};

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
    }
}

/// Every command, in the order of the menus.
pub fn commands() -> impl Iterator<Item = SculptCommand> {
    let all = visible::ALL
        .into_iter()
        .chain(mask::ALL)
        .chain(take::OF_MASK)
        .chain(groups::ALL)
        .chain([take::OF_GROUP]);
    (0..)
        .zip(all)
        .map(|(order, command)| SculptCommand { order, ..command })
}
