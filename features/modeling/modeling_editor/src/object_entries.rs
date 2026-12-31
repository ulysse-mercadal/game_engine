//! What the user can do to the objects from the menus of the workspace, besides what plugins bring.

use crate::object_drag::Kind;
use crate::tool::TOGGLE;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
use editor_api::ui_kit::Icon;
use modeling_editor_types::{OperationMenu, RightClick, menus};

/// What the user can do to objects without leaving the workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectAction {
    /// Changes the mesh of the last one.
    EditMesh,
    Follow(Kind),
    Duplicate,
    /// The copies change with the first ones.
    DuplicateLinked,
    Delete,
    /// Writes another name for the last one.
    Rename,
    /// Puts them below the last one.
    Attach,
    /// Takes them out of the ones that they are below.
    Detach,
    Group,
    Hide,
    HideOthers,
    ShowAll,
    SelectAll,
    SelectNothing,
    SelectOthers,
    /// Opens the window with the shapes.
    Add,
}

impl ObjectAction {
    /// Whether it does something when no object is selected.
    pub fn is_for_nothing(self) -> bool {
        matches!(
            self,
            Self::ShowAll | Self::SelectAll | Self::SelectNothing | Self::SelectOthers | Self::Add
        )
    }
}

/// A line of the menus.
#[derive(Clone, Copy, Debug)]
pub struct ObjectEntry {
    pub label: &'static str,
    pub icon: Icon,
    pub shortcuts: &'static [KeyboardShortcut],
    pub action: ObjectAction,
    /// `None` for one that is only in the menu of the right button of the mouse.
    pub menu: Option<&'static OperationMenu>,
    /// Where it is in its menu, see [`OperationMenu::order`].
    pub order: i32,
    /// Where it is in the menu of the right button of the mouse. `None` if it is not there.
    pub right_click: Option<RightClick>,
}

impl ObjectEntry {
    /// A line that is only in the menu of the right button of the mouse, without shortcuts.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads, in English.
    /// * `icon` - Its icon.
    /// * `action` - What it does.
    const fn new(label: &'static str, icon: Icon, action: ObjectAction) -> Self {
        Self {
            label,
            icon,
            shortcuts: &[],
            action,
            menu: None,
            order: 0,
            right_click: None,
        }
    }

    /// Also does it with keys.
    ///
    /// # Arguments
    ///
    /// * `shortcuts` - The keys.
    const fn keys(mut self, shortcuts: &'static [KeyboardShortcut]) -> Self {
        self.shortcuts = shortcuts;
        self
    }

    /// Puts it in a menu.
    ///
    /// # Arguments
    ///
    /// * `menu` - The menu.
    /// * `order` - Where it is there.
    const fn at(mut self, menu: &'static OperationMenu, order: i32) -> Self {
        self.menu = Some(menu);
        self.order = order;
        self
    }

    /// Also puts it in the menu of the right button of the mouse.
    ///
    /// # Arguments
    ///
    /// * `order` - Where it is there.
    const fn at_right_click(mut self, order: i32) -> Self {
        self.right_click = Some(RightClick::new(order));
        self
    }
}

/// Moves, turns and resizes.
const TRANSFORM: OperationMenu =
    OperationMenu::new("modeling.transform_objects", "Transform", 10).inside(&menus::OBJECT);
/// What is below what.
const PARENT: OperationMenu = OperationMenu::new("modeling.parent", "Parent", 30)
    .inside(&menus::OBJECT)
    .at_right_click(RightClick::new(32));
const SHOW: OperationMenu =
    OperationMenu::new("modeling.show_objects", "Show and hide", 60).inside(&menus::OBJECT);

/// A shortcut without modifiers.
///
/// # Arguments
///
/// * `key` - The key.
const fn key(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

pub const OBJECT_ENTRIES: &[ObjectEntry] = &[
    ObjectEntry::new("Everything", Icon::Select, ObjectAction::SelectAll)
        .keys(&[key(Key::A)])
        .at(&menus::SELECT, 10),
    ObjectEntry::new("Nothing", Icon::Close, ObjectAction::SelectNothing)
        .keys(&[KeyboardShortcut::new(Modifiers::ALT, Key::A)])
        .at(&menus::SELECT, 11),
    ObjectEntry::new("Invert", Icon::Swap, ObjectAction::SelectOthers)
        .keys(&[KeyboardShortcut::new(Modifiers::COMMAND, Key::I)])
        .at(&menus::SELECT, 12),
    ObjectEntry::new("Edit the mesh", Icon::Mesh, ObjectAction::EditMesh)
        .keys(&[TOGGLE])
        .at_right_click(0),
    ObjectEntry::new("Move", Icon::Move, ObjectAction::Follow(Kind::Move))
        .keys(&[key(Key::G)])
        .at(&TRANSFORM, 10)
        .at_right_click(20),
    ObjectEntry::new("Rotate", Icon::Rotate, ObjectAction::Follow(Kind::Turn))
        .keys(&[key(Key::R)])
        .at(&TRANSFORM, 11)
        .at_right_click(21),
    ObjectEntry::new("Resize", Icon::Scale, ObjectAction::Follow(Kind::Resize))
        .keys(&[key(Key::S)])
        .at(&TRANSFORM, 12)
        .at_right_click(22),
    ObjectEntry::new("Duplicate", Icon::Duplicate, ObjectAction::Duplicate)
        .keys(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::D)])
        .at(&menus::OBJECT, 20)
        .at_right_click(40),
    ObjectEntry::new(
        "Duplicate with the same mesh",
        Icon::Duplicate,
        ObjectAction::DuplicateLinked,
    )
    .keys(&[KeyboardShortcut::new(Modifiers::ALT, Key::D)])
    .at(&menus::OBJECT, 21)
    .at_right_click(41),
    ObjectEntry::new("Below the last one", Icon::Link, ObjectAction::Attach).at(&PARENT, 10),
    ObjectEntry::new("Out of the parent", Icon::Detach, ObjectAction::Detach)
        .keys(&[KeyboardShortcut::new(Modifiers::ALT, Key::P)])
        .at(&PARENT, 11),
    ObjectEntry::new("Make a group", Icon::Group, ObjectAction::Group)
        .keys(&[KeyboardShortcut::new(Modifiers::COMMAND, Key::G)])
        .at(&menus::OBJECT, 31),
    ObjectEntry::new("Hide", Icon::Hidden, ObjectAction::Hide)
        .keys(&[key(Key::H)])
        .at(&SHOW, 10)
        .at_right_click(50),
    ObjectEntry::new("Hide the others", Icon::Hidden, ObjectAction::HideOthers)
        .keys(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::H)])
        .at(&SHOW, 11)
        .at_right_click(51),
    ObjectEntry::new("Show what is hidden", Icon::Visible, ObjectAction::ShowAll)
        .keys(&[KeyboardShortcut::new(Modifiers::ALT, Key::H)])
        .at(&SHOW, 12),
    ObjectEntry::new("Rename", Icon::Pen, ObjectAction::Rename)
        .keys(&[key(Key::F2)])
        .at(&menus::OBJECT, 70)
        .at_right_click(42),
    ObjectEntry::new("Delete", Icon::Delete, ObjectAction::Delete)
        .keys(&[key(Key::X), key(Key::Delete)])
        .at(&menus::OBJECT, 71)
        .at_right_click(60),
];

/// The menu of the right button of the mouse while nothing is selected.
pub const WITHOUT_SELECTION: &[ObjectEntry] = &[
    ObjectEntry::new("Add", Icon::Add, ObjectAction::Add)
        .keys(menus::ADD.shortcuts)
        .at_right_click(10),
    ObjectEntry::new("Select everything", Icon::Select, ObjectAction::SelectAll)
        .keys(&[key(Key::A)])
        .at_right_click(20),
    ObjectEntry::new("Show what is hidden", Icon::Visible, ObjectAction::ShowAll)
        .keys(&[KeyboardShortcut::new(Modifiers::ALT, Key::H)])
        .at_right_click(21),
];
