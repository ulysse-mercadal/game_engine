//! What the workspace of modeling does to whole objects that have a mesh: divide, join, and keep
//! what is around the mesh in it.

mod apply;
mod convert;
mod join;
mod mirror;
mod modifiers;
mod origin;
mod reset;
mod separate;
mod shade;
mod shading_choice;
mod targets;

use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Language;
use editor_api::{Action, EditorPlugin, EditorRegistrar, export_editor_plugin};
use engine_api::Manifest;
use modeling_editor_types::{MenuAction, MenuActions, OperationMenu, WorkOn};

#[derive(Default)]
struct ObjectToolsEditor;

export_editor_plugin!(ObjectToolsEditor);

impl EditorPlugin for ObjectToolsEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("object_tools_editor", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    /// Lines are in the menus in this order.
    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        join::register(registrar);
        separate::register(registrar);
        mirror::register(registrar);
        origin::register(registrar);
        apply::register(registrar);
        reset::register(registrar);
        shade::register(registrar);
        shading_choice::register(registrar);
        convert::register(registrar);
        modifiers::register(registrar);
    }
}

/// A shortcut of a tool.
///
/// # Arguments
///
/// * `modifiers` - The keys to hold.
/// * `key` - The key to press.
const fn shortcut(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// A line for the user who works on whole objects.
///
/// # Arguments
///
/// * `label` - What the user reads.
/// * `menu` - The menu that has it.
/// * `action` - What it runs.
fn line(label: &'static str, menu: &'static OperationMenu, action: impl Action) -> MenuAction {
    MenuAction::new(label, menu, action).only_on(WorkOn::Objects)
}

/// Adds lines to the menus.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
/// * `lines` - The lines.
fn provide(registrar: &mut EditorRegistrar, lines: impl IntoIterator<Item = MenuAction>) {
    for line in lines {
        registrar.provide::<MenuActions>(Box::new(line));
    }
}
