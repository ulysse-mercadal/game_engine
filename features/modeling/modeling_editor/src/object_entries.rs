//! What the user can do to the objects from the menus of the workspace, besides what plugins bring.

use crate::clipboard::CopiedObjects;
use crate::keys;
use crate::menu_layout::{
    DEFORM, GENERATE, MODIFIER_DATA, PARENT, SHOW_OBJECTS, TRANSFORM_OBJECTS,
};
use crate::menus::Line;
use crate::modifier_actions::AddModifier;
use crate::modifiers_panel::{known, looks};
use crate::object_drag::Kind;
use crate::tool::TOGGLE;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{Icon, tr};
use modeling_editor_types::{MenuAction, ModifierLook, OperationMenu, WorkOn, menus};
use scene_editor_types::{AskedView, Side, ToolView};
use scene_types::LeftOut;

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
    /// Keeps them as they are now, to paste them.
    Copy,
    Paste,
    /// Opens the list of the layers.
    ChangeLayer,
    /// Moves the eye, or changes which objects it sees.
    See(AskedView),
}

impl ObjectAction {
    /// Whether it does something when no object is selected.
    pub fn is_for_nothing(self) -> bool {
        matches!(
            self,
            Self::ShowAll
                | Self::SelectAll
                | Self::SelectNothing
                | Self::SelectOthers
                | Self::Add
                | Self::Paste
                | Self::See(_)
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
    /// `None` for one that is only in a menu of the right button of the mouse.
    pub menu: Option<&'static OperationMenu>,
    /// Where it is in its menu, see [`OperationMenu::order`].
    pub order: i32,
}

impl ObjectEntry {
    /// What the user reads for its keys. Empty without any.
    ///
    /// # Arguments
    ///
    /// * `ui` - Any part of the window.
    pub fn keys_text(&self, ui: &Ui) -> String {
        match self.action {
            ObjectAction::See(AskedView::From(side)) => side.keys(),
            ObjectAction::Add => keys::name(ui, menus::ADD.shortcuts),
            _ => keys::name(ui, self.shortcuts),
        }
    }

    /// A line that is in no menu by itself, without shortcuts.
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
}

/// A line of the menus, as it is now.
#[derive(Clone, Copy, Debug)]
pub struct ObjectLine {
    pub entry: ObjectEntry,
    /// Whether it does something now.
    pub is_enabled: bool,
    /// For one that is on or off.
    pub is_on: Option<bool>,
}

impl ObjectLine {
    /// The line of an entry.
    ///
    /// # Arguments
    ///
    /// * `entry` - The entry.
    /// * `ctx` - What the line depends on.
    fn new(entry: ObjectEntry, ctx: &ToolView) -> Self {
        let is_isolated = ctx.session.get::<LeftOut>().is_some();
        let has_selection = !ctx.selection.entities().is_empty();
        let isolates = entry.action == ObjectAction::See(AskedView::Isolated);
        Self {
            entry,
            is_enabled: match entry.action {
                ObjectAction::Paste => ctx.session.get::<CopiedObjects>().is_some(),
                action => has_selection || action.is_for_nothing(),
            },
            is_on: isolates.then_some(is_isolated),
        }
    }
}

/// The lines for whole objects.
///
/// # Arguments
///
/// * `ctx` - What the lines depend on.
pub fn object_lines(ctx: &ToolView) -> Vec<Line> {
    let own = OBJECT_ENTRIES.iter();
    let own = own.map(|entry| Line::Object(ObjectLine::new(*entry, ctx)));
    let main = ctx.selection.main();
    let mut added = Line::all(Vec::new(), ctx.extensions, WorkOn::Objects);
    for line in &mut added {
        if let (Line::Action(action), Some(main)) = (line, main) {
            let is_on = action.is_chosen.map(|is_chosen| is_chosen(ctx.world, main));
            action.is_on = is_on.unwrap_or(false);
        }
    }
    let modifiers = modifier_lines(ctx).into_iter().map(Line::Action);
    own.chain(added).chain(modifiers).collect()
}

/// A line that adds each modifier.
///
/// # Arguments
///
/// * `ctx` - What brings them.
fn modifier_lines(ctx: &ToolView) -> Vec<MenuAction> {
    let known = known(ctx.world);
    let mut lines: Vec<_> = looks(ctx.extensions)
        .into_iter()
        .filter(|look| known.contains(&look.component))
        .filter_map(|look| {
            let menu = match look.group {
                ModifierLook::DEFORM => &DEFORM,
                ModifierLook::GENERATE => &GENERATE,
                _ => &MODIFIER_DATA,
            };
            let shown = ctx.looks.get(look.component)?;
            let action = AddModifier {
                kind: look.component.to_owned(),
                ..AddModifier::default()
            };
            Some(MenuAction::new(shown.label, menu, action).icon(shown.icon))
        })
        .collect();
    lines.sort_by_key(|line| tr(line.label));
    lines
}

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
    ObjectEntry::new("Edit the mesh", Icon::Mesh, ObjectAction::EditMesh).keys(&[TOGGLE]),
    ObjectEntry::new("Move", Icon::Move, ObjectAction::Follow(Kind::Move))
        .keys(&[key(Key::G)])
        .at(&TRANSFORM_OBJECTS, 10),
    ObjectEntry::new("Rotate", Icon::Rotate, ObjectAction::Follow(Kind::Turn))
        .keys(&[key(Key::R)])
        .at(&TRANSFORM_OBJECTS, 11),
    ObjectEntry::new("Resize", Icon::Scale, ObjectAction::Follow(Kind::Resize))
        .keys(&[key(Key::S)])
        .at(&TRANSFORM_OBJECTS, 12),
    ObjectEntry::new("Duplicate", Icon::Duplicate, ObjectAction::Duplicate)
        .keys(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::D)])
        .at(&menus::OBJECT, 20),
    ObjectEntry::new(
        "Duplicate with the same mesh",
        Icon::Duplicate,
        ObjectAction::DuplicateLinked,
    )
    .keys(&[KeyboardShortcut::new(Modifiers::ALT, Key::D)])
    .at(&menus::OBJECT, 21),
    ObjectEntry::new("Below the last one", Icon::Link, ObjectAction::Attach)
        .keys(&[KeyboardShortcut::new(Modifiers::COMMAND, Key::P)])
        .at(&PARENT, 10),
    ObjectEntry::new("Out of the parent", Icon::Detach, ObjectAction::Detach)
        .keys(&[KeyboardShortcut::new(Modifiers::ALT, Key::P)])
        .at(&PARENT, 11),
    ObjectEntry::new("Make a group", Icon::Group, ObjectAction::Group)
        .keys(&[KeyboardShortcut::new(Modifiers::COMMAND, Key::G)])
        .at(&menus::OBJECT, 31),
    ObjectEntry::new("Hide the selection", Icon::Hidden, ObjectAction::Hide)
        .keys(&[key(Key::H)])
        .at(&SHOW_OBJECTS, 10),
    ObjectEntry::new("Hide the rest", Icon::Hidden, ObjectAction::HideOthers)
        .keys(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::H)])
        .at(&SHOW_OBJECTS, 11),
    ObjectEntry::new("Show what is hidden", Icon::Visible, ObjectAction::ShowAll)
        .keys(&[KeyboardShortcut::new(Modifiers::ALT, Key::H)])
        .at(&SHOW_OBJECTS, 12),
    ObjectEntry::new("Rename…", Icon::Pen, ObjectAction::Rename)
        .keys(&[key(Key::F2)])
        .at(&menus::OBJECT, 70),
    ObjectEntry::new("Delete", Icon::Delete, ObjectAction::Delete)
        .keys(&[key(Key::X), key(Key::Delete)])
        .at(&menus::OBJECT, 71),
    ObjectEntry::new("Copy", Icon::Duplicate, ObjectAction::Copy)
        .keys(&[KeyboardShortcut::new(Modifiers::COMMAND, Key::C)])
        .at(&menus::OBJECT, 24),
    ObjectEntry::new("Paste", Icon::Duplicate, ObjectAction::Paste)
        .keys(&[KeyboardShortcut::new(Modifiers::COMMAND, Key::V)])
        .at(&menus::OBJECT, 25),
    ObjectEntry::new("Change the layer…", Icon::Layer, ObjectAction::ChangeLayer)
        .keys(&[key(Key::M)])
        .at(&menus::OBJECT, 32),
    ObjectEntry::new("Add a shape…", Icon::Add, ObjectAction::Add),
    ObjectEntry::new(
        "Isolate the selection",
        Icon::SeeThrough,
        ObjectAction::See(AskedView::Isolated),
    )
    .keys(&[
        key(Key::Slash),
        KeyboardShortcut::new(Modifiers::SHIFT, Key::Slash),
    ]),
    ObjectEntry::new(
        "Look at everything",
        Icon::Visible,
        ObjectAction::See(AskedView::Everything),
    )
    .keys(&[key(Key::Home)]),
    look_from("From the front", Side::Front),
    look_from("From the right", Side::Right),
    look_from("From the top", Side::Top),
];

/// Looks at the scene from a side.
///
/// # Arguments
///
/// * `label` - What the user reads, in English.
/// * `side` - The side.
const fn look_from(label: &'static str, side: Side) -> ObjectEntry {
    ObjectEntry::new(
        label,
        Icon::Camera,
        ObjectAction::See(AskedView::From(side)),
    )
}
