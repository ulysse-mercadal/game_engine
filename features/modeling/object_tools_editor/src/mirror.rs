use crate::{line, provide, shortcut};
use editor_api::EditorRegistrar;
use editor_api::egui::{Key, Modifiers};
use glam::Vec3;
use modeling_editor_types::{OperationMenu, RightClick, menus};
use scene_editor_types::Resize;

const MENU: OperationMenu = OperationMenu::new("object_tools.mirror", "Mirror", 12)
    .opened_with(&[shortcut(Modifiers::COMMAND, Key::M)])
    .inside(&menus::OBJECT)
    .at_right_click(RightClick::new(23));

/// Adds the lines that turn objects into their reflection, along their own axes.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let axes = [
        ("Along X", Vec3::X),
        ("Along Y", Vec3::Y),
        ("Along Z", Vec3::Z),
    ];
    let lines = axes.map(|(label, axis)| {
        let mirror = Resize {
            by: Vec3::ONE - axis * 2.0,
            ..Resize::default()
        };
        line(label, &MENU, mirror)
    });
    provide(registrar, lines);
}
