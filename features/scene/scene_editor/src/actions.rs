//! Tells the editor what the user and AIs can do to the objects of the scene.

use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Icon;
use editor_api::{ActionEntry, ActionLook, EditorRegistrar, FieldLook};
use scene_editor_types::{
    ActivateObjects, AddObject, Align, Axis, ChangeLayer, DeleteObjects, DuplicateObjects,
    MakeGroup, Move, MoveObjects, PlaceObjects, RenameObject, Resize, SelectObjects, ShowObjects,
    Turn,
};

pub const DUPLICATE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::D);
pub const GROUP: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::G);
const NEW: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::N);

/// Adds all of them, in the order of the menu.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let new = ActionEntry::new("New object", AddObject::default());
    let look = ActionLook::new("New object").entry(new.icon(Icon::Add).shortcut(NEW));
    registrar.action(look);
    let duplicate = ActionEntry::new("Duplicate", DuplicateObjects::default());
    let duplicate = duplicate.icon(Icon::Duplicate).shortcut(DUPLICATE);
    registrar.action(ActionLook::new("Duplicate").entry(duplicate));
    let group = ActionEntry::new("Make a group", MakeGroup::default());
    let group = group.icon(Icon::Group).shortcut(GROUP);
    registrar.action(ActionLook::new("Make a group").entry(group));
    let mut align = ActionLook::new("Align").field(FieldLook::new("axis", "Axis"));
    for axis in Axis::ALL {
        let objects = Vec::new();
        align = align.entry(ActionEntry::new(axis.label(), Align { objects, axis }));
    }
    registrar.action(align);
    let hide = ActionEntry::new("Hide or show", ShowObjects::default());
    let hide = hide.icon(Icon::Hidden);
    let hide = hide.shortcut(KeyboardShortcut::new(Modifiers::NONE, Key::H));
    registrar.action(ActionLook::new("Hide or show").entry(hide));
    let delete = ActionEntry::new("Delete", DeleteObjects::default()).icon(Icon::Delete);
    let delete = delete.shortcut(KeyboardShortcut::new(Modifiers::NONE, Key::Delete));
    registrar.action(ActionLook::new("Delete").entry(delete));
    registrar.action(ActionLook::<ActivateObjects>::new("Enable or disable"));
    registrar.action(ActionLook::<MoveObjects>::new("Move in the hierarchy"));
    registrar.action(ActionLook::<RenameObject>::new("Rename"));
    registrar.action(ActionLook::<Move>::new("Move"));
    registrar.action(
        ActionLook::<Turn>::new("Rotate").field(FieldLook::new("angle", "Angle").unit("°")),
    );
    registrar.action(ActionLook::<Resize>::new("Resize"));
    registrar.action(ActionLook::<PlaceObjects>::new("Place objects"));
    registrar.action(ActionLook::<ChangeLayer>::new("Change the layer"));
    registrar.action(ActionLook::<SelectObjects>::new("Select"));
}
