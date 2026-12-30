use crate::{KeptSettings, MeshToolLook, Switch, WorkOn};
use edit_mesh_types::Domain;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, PointerButton};
use editor_api::ui_kit::Icon;
use editor_api::{ComponentLook, FieldLook};
use engine_api::ecs::{ComponentDescriptor, Value};

engine_api::extension_point! {
    /// How the user reaches the operations, and how their settings are shown.
    pub OperationLooks("modeling.operation_looks"): OperationLook
}

/// How the workspace shows an operation of `modeling_types`.
///
/// ```
/// # use modeling_editor_types::{OperationEntry, OperationLook, menus};
/// # use editor_api::FieldLook;
/// # use editor_api::egui::Key;
/// OperationLook::new("mesh.move")
///     .field(FieldLook::new("offset", "Distance").unit("m"))
///     .entry(OperationEntry::new("Move", &menus::MESH).key(Key::G).follows_mouse());
/// ```
#[derive(Clone, Debug)]
pub struct OperationLook {
    /// With the id of the operation and the names of its settings.
    pub settings: ComponentLook,
    pub entries: Vec<OperationEntry>,
    /// Names of the settings that the next operations start with.
    pub kept: Vec<&'static str>,
}

/// A line of a menu that starts an operation. One operation can have several ones, with
/// different settings.
#[derive(Clone, Debug)]
pub struct OperationEntry {
    /// What the user reads.
    pub label: &'static str,
    pub icon: Option<Icon>,
    /// `None` for one that only has a shortcut.
    pub menu: Option<&'static OperationMenu>,
    /// Where it is in its menu, see [`OperationMenu::order`].
    pub order: i32,
    /// Where it is in the menu of the right button of the mouse. `None` if it is not there.
    pub right_click: Option<RightClick>,
    /// While the mouse is over the view, and the user edits a mesh.
    pub shortcuts: Vec<KeyboardShortcut>,
    /// Starts with a click of this button while these keys are held.
    pub click: Option<(PointerButton, Modifiers)>,
    /// Only while the user selects these elements.
    pub selects: Option<Domain>,
    /// Only to add an object, and not while the user edits a mesh.
    pub is_for_objects: bool,
    /// The settings that are not the usual ones.
    pub preset: Vec<(&'static str, Value)>,
    /// Whether the user moves the mouse to choose the settings, then clicks.
    pub follows_mouse: bool,
    /// What goes with the mouse, if the operation takes something from a place to another one. The magnet of the
    /// workspace can then stop it on a mesh.
    pub carried: Option<Carried>,
    /// What gives a value to one of the settings when it starts.
    pub target: Option<Target>,
    /// Settings that get what the user sees when it starts.
    pub given: Vec<(&'static str, Given)>,
    /// The largest elements that the operation leaves selected. If the user selects larger ones, such
    /// as faces for a result made of edges, they select these from then on, to see it.
    pub result: Option<Domain>,
    /// The operations to try in place of this one when its key is pressed again while the mouse moves.
    /// The first one that can be done starts.
    pub again: &'static [&'static str],
    /// The tool that starts the operation where the user drags the mouse, if there is one.
    pub tool: Option<MeshToolLook>,
    /// The id of a tool that can also do this operation: the user finds its label in the panel of the tool,
    /// among the ways to use it.
    pub way_of: Option<&'static str>,
    /// The names of the settings that the mouse gives, once the user holds the operation as a tool or draws
    /// the shape. They are not in the panel of the tool.
    pub by_mouse: &'static [&'static str],
    /// Keys that change a setting while the mouse moves.
    pub switches: &'static [Switch],
    /// What the user can hold in the view to start it, once it is their tool. `None` for nothing: they drag
    /// anywhere.
    pub handle: Option<MotionHandle>,
}

/// Handles in the view that start an operation, where the selection is. They are those of the tools that move and
/// resize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionHandle {
    /// Those that move, for what goes to another place.
    Move,
    /// The same, with an arrow out of the selected faces if no axis goes there. The middle also follows it.
    Pull,
    /// Only an arrow out of the selection, for a distance that goes where the surface looks.
    Out,
    /// The circle that resizes, to pull out or to push in.
    Size,
    /// The point in the middle that goes anywhere.
    Middle,
    /// The same point, on the selected edge or vertex that is the closest to the user.
    Closest,
    /// A point that slides along the edge that the operation [targets](Target::Edge), once the user chose it.
    AlongEdge,
}

/// What an operation takes from a place to another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    /// The selection, which is not where it was anymore.
    Selection,
    /// A copy of the selection, or something that stays linked to it.
    Copy,
}

/// What an operation works on, apart from the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// This setting gets the number of the edge under the mouse. While the mouse moves, the
    /// user sees what the operation would do, and it only starts with a click.
    Edge(&'static str),
    /// This setting gets the number of the vertex under the mouse.
    Vertex(&'static str),
    /// This setting gets the number of the face under the mouse.
    Face(&'static str),
}

impl Target {
    /// The kind of the element, and the name of the setting that gets its number.
    pub fn setting(self) -> (Domain, &'static str) {
        match self {
            Self::Edge(name) => (Domain::Edge, name),
            Self::Vertex(name) => (Domain::Vertex, name),
            Self::Face(name) => (Domain::Face, name),
        }
    }
}

/// What an operation cannot know from the mesh. An AI gives the setting by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    /// Where the [cursor](crate::Cursor) is, in the mesh.
    Cursor,
    /// Where the mouse is, in the mesh: as far from the user as the middle of the selection, or as the
    /// [cursor](crate::Cursor) if nothing is selected.
    Pointer,
    /// The axes of the view, in the mesh: to the right, up and towards the user.
    View,
    /// The normal of a level plane, in the mesh.
    Up,
    /// Where the user looks from, in the mesh, or nothing in a view without perspective.
    Eye,
    /// The direction that the user looks to in the middle of the view, in the mesh.
    Sight,
    /// The outlines of the other selected objects as the user sees them, as `DrawnLine`s of
    /// `mesh_operations`.
    Outlines,
    /// Where the object is, as an `ObjectSpace` of `modeling_types`.
    Object,
    /// Between two lines of the grid that the user follows, in meters.
    GridStep,
    /// The last [direction](crate::CopiedNormal) that the user copied.
    CopiedNormal,
}

/// The place of a line, or of a menu, in the menu that the right button of the mouse opens over the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RightClick {
    /// See [`OperationMenu::order`].
    pub order: i32,
    /// The elements that the user must select to see it. Empty for any of them, and for objects.
    pub selects: &'static [Domain],
}

impl RightClick {
    /// A place for whatever the user selects.
    ///
    /// # Arguments
    ///
    /// * `order` - Where it is.
    pub const fn new(order: i32) -> Self {
        Self {
            order,
            selects: &[],
        }
    }

    /// Only shows it while the user selects some elements.
    ///
    /// # Arguments
    ///
    /// * `selects` - The kinds of elements.
    #[must_use]
    pub const fn only_for(mut self, selects: &'static [Domain]) -> Self {
        self.selects = selects;
        self
    }

    /// Whether it is there.
    ///
    /// # Arguments
    ///
    /// * `selects` - The kind of the elements that the user selects. `None` for objects.
    pub fn is_for(&self, selects: Option<Domain>) -> bool {
        self.selects.is_empty() || selects.is_some_and(|selects| self.selects.contains(&selects))
    }
}

/// Operations that are together in a list over the view and in the menu of the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationMenu {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// The one with the smallest number comes first. In a menu, a line is drawn between those that do not have the
    /// same tens.
    pub order: i32,
    /// They open it under the mouse.
    pub shortcuts: &'static [KeyboardShortcut],
    /// The menu that has it as one of its lines, instead of the row over the view.
    pub inside: Option<&'static OperationMenu>,
    /// Where it is in the menu of the right button of the mouse. `None` if it is not there.
    pub right_click: Option<RightClick>,
}

impl OperationMenu {
    /// A list over the view, without shortcuts.
    ///
    /// # Arguments
    ///
    /// * `id` - A stable name, prefixed by the plugin.
    /// * `label` - What the user reads, in English.
    /// * `order` - Where it is. The one with the smallest number comes first.
    pub const fn new(id: &'static str, label: &'static str, order: i32) -> Self {
        Self {
            id,
            label,
            order,
            shortcuts: &[],
            inside: None,
            right_click: None,
        }
    }

    /// Opens the menu under the mouse with keys.
    ///
    /// # Arguments
    ///
    /// * `shortcuts` - The keys.
    #[must_use]
    pub const fn opened_with(mut self, shortcuts: &'static [KeyboardShortcut]) -> Self {
        self.shortcuts = shortcuts;
        self
    }

    /// Puts the menu in another one.
    ///
    /// # Arguments
    ///
    /// * `menu` - The other one.
    #[must_use]
    pub const fn inside(mut self, menu: &'static Self) -> Self {
        self.inside = Some(menu);
        self
    }

    /// Also puts the menu in the one of the right button of the mouse.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is there.
    #[must_use]
    pub const fn at_right_click(mut self, place: RightClick) -> Self {
        self.right_click = Some(place);
        self
    }
}

impl OperationLook {
    /// An operation without any setting nor entry.
    ///
    /// # Arguments
    ///
    /// * `operation` - The id of its settings.
    pub fn new(operation: &'static str) -> Self {
        Self {
            settings: ComponentLook::new(operation, Icon::Mesh),
            entries: Vec::new(),
            kept: Vec::new(),
        }
    }

    /// The id of the settings of the operation.
    pub fn id(&self) -> &'static str {
        self.settings.id
    }

    /// Adds a setting.
    ///
    /// # Arguments
    ///
    /// * `field` - How to show it.
    #[must_use]
    pub fn field(mut self, field: FieldLook) -> Self {
        self.settings = self.settings.field(field);
        self
    }

    /// Puts settings together below a title that starts closed.
    ///
    /// # Arguments
    ///
    /// * `label` - The title, in English.
    /// * `fields` - The names of the settings, in the code.
    #[must_use]
    pub fn group(mut self, label: &'static str, fields: &'static [&'static str]) -> Self {
        self.settings = self.settings.group(label, fields);
        self
    }

    /// Adds a way to start the operation.
    ///
    /// # Arguments
    ///
    /// * `entry` - The way.
    #[must_use]
    pub fn entry(mut self, entry: OperationEntry) -> Self {
        self.entries.push(entry);
        self
    }

    /// The settings that the operation starts with. `None` if they have no usual values.
    ///
    /// # Arguments
    ///
    /// * `descriptor` - The settings that the operation has.
    /// * `entry` - The line that the user chose.
    /// * `kept` - What was kept from the operations before.
    pub fn first_settings(
        &self,
        descriptor: &ComponentDescriptor,
        entry: &OperationEntry,
        kept: Option<&KeptSettings>,
    ) -> Option<Value> {
        let mut settings = (descriptor.default_value)().ok()?;
        if let Some(kept) = kept {
            kept.fill(&mut settings, &self.kept);
        }
        for (name, value) in &entry.preset {
            if let Some(field) = settings.get_mut(name) {
                field.clone_from(value);
            }
        }
        Some(settings)
    }

    /// The next operations that have a setting with this name start with the same value.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the setting.
    #[must_use]
    pub fn keep(mut self, name: &'static str) -> Self {
        self.kept.push(name);
        self
    }
}

impl OperationEntry {
    /// An entry of a menu.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads.
    /// * `menu` - The menu.
    pub fn new(label: &'static str, menu: &'static OperationMenu) -> Self {
        Self {
            menu: Some(menu),
            ..Self::hidden(label)
        }
    }

    /// An entry that is only reached by its shortcut.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads.
    pub fn hidden(label: &'static str) -> Self {
        Self {
            label,
            icon: None,
            menu: None,
            order: 0,
            right_click: None,
            shortcuts: Vec::new(),
            click: None,
            selects: None,
            is_for_objects: false,
            preset: Vec::new(),
            follows_mouse: false,
            carried: None,
            target: None,
            given: Vec::new(),
            result: None,
            again: &[],
            tool: None,
            way_of: None,
            by_mouse: &[],
            switches: &[],
            handle: None,
        }
    }

    /// Adds an icon to the entry.
    ///
    /// # Arguments
    ///
    /// * `icon` - The icon.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a shortcut of one key.
    ///
    /// # Arguments
    ///
    /// * `key` - The key.
    #[must_use]
    pub fn key(self, key: Key) -> Self {
        self.shortcut(Modifiers::NONE, key)
    }

    /// Adds a shortcut.
    ///
    /// # Arguments
    ///
    /// * `modifiers` - The keys to hold with it.
    /// * `key` - The key.
    #[must_use]
    pub fn shortcut(mut self, modifiers: Modifiers, key: Key) -> Self {
        self.shortcuts.push(KeyboardShortcut::new(modifiers, key));
        self
    }

    /// See [`is_for_objects`](Self::is_for_objects).
    #[must_use]
    pub fn for_objects(mut self) -> Self {
        self.is_for_objects = true;
        self
    }

    /// See [`click`](Self::click).
    ///
    /// # Arguments
    ///
    /// * `button` - The button of the mouse.
    /// * `modifiers` - The keys to hold during the click.
    #[must_use]
    pub fn clicked_with(mut self, button: PointerButton, modifiers: Modifiers) -> Self {
        self.click = Some((button, modifiers));
        self
    }

    /// See [`selects`](Self::selects).
    ///
    /// # Arguments
    ///
    /// * `elements` - The elements.
    #[must_use]
    pub fn only_for(mut self, elements: Domain) -> Self {
        self.selects = Some(elements);
        self
    }

    /// See [`given`](Self::given).
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the setting.
    /// * `given` - What it gets.
    #[must_use]
    pub fn given(mut self, name: &'static str, given: Given) -> Self {
        self.given.push((name, given));
        self
    }

    /// Starts with this value for a setting.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the setting.
    /// * `value` - Its value.
    #[must_use]
    pub fn with(mut self, name: &'static str, value: impl Into<Value>) -> Self {
        self.preset.push((name, value.into()));
        self
    }

    /// Lets the user move the mouse to change the settings, right after the operation
    /// starts.
    #[must_use]
    pub fn follows_mouse(mut self) -> Self {
        self.follows_mouse = true;
        self
    }

    /// Lets the user take something to another place with the mouse.
    ///
    /// # Arguments
    ///
    /// * `carried` - What goes there.
    #[must_use]
    pub fn carries(mut self, carried: Carried) -> Self {
        self.follows_mouse = true;
        self.carried = Some(carried);
        self
    }

    /// Gives what is under the mouse to a setting.
    ///
    /// # Arguments
    ///
    /// * `target` - What to look for, and the setting.
    #[must_use]
    pub fn target(mut self, target: Target) -> Self {
        self.target = Some(target);
        self
    }

    /// See [`again`](Self::again).
    ///
    /// # Arguments
    ///
    /// * `operations` - The ids of the operations.
    #[must_use]
    pub fn again(mut self, operations: &'static [&'static str]) -> Self {
        self.again = operations;
        self
    }

    /// Also makes it a tool that the user holds: a click selects as without a tool, and a drag starts the
    /// operation. Its keys are those of the entry.
    ///
    /// # Arguments
    ///
    /// * `look` - How the user finds the tool.
    #[must_use]
    pub fn held_as(mut self, look: MeshToolLook) -> Self {
        self.tool = Some(look.only_on(WorkOn::Mesh).selects());
        self
    }

    /// See [`way_of`](Self::way_of).
    ///
    /// # Arguments
    ///
    /// * `tool` - The id of the tool.
    #[must_use]
    pub fn way_of(mut self, tool: &'static str) -> Self {
        self.way_of = Some(tool);
        self
    }

    /// Puts it somewhere in its menu.
    ///
    /// # Arguments
    ///
    /// * `order` - See [`OperationMenu::order`].
    #[must_use]
    pub fn at(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    /// Also puts it in the menu of the right button of the mouse.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is there.
    #[must_use]
    pub fn at_right_click(mut self, place: RightClick) -> Self {
        self.right_click = Some(place);
        self
    }

    /// See [`by_mouse`](Self::by_mouse).
    ///
    /// # Arguments
    ///
    /// * `names` - The names of the settings.
    #[must_use]
    pub fn by_mouse(mut self, names: &'static [&'static str]) -> Self {
        self.by_mouse = names;
        self
    }

    /// See [`switches`](Self::switches).
    ///
    /// # Arguments
    ///
    /// * `switches` - The keys, with their settings.
    #[must_use]
    pub fn switched_by(mut self, switches: &'static [Switch]) -> Self {
        self.switches = switches;
        self
    }

    /// See [`handle`](Self::handle).
    ///
    /// # Arguments
    ///
    /// * `handle` - The handles.
    #[must_use]
    pub fn handle(mut self, handle: MotionHandle) -> Self {
        self.handle = Some(handle);
        self
    }

    /// See [`result`](Self::result).
    ///
    /// # Arguments
    ///
    /// * `elements` - The elements.
    #[must_use]
    pub fn leaves(mut self, elements: Domain) -> Self {
        self.result = Some(elements);
        self
    }
}

/// The usual menus. Plugins can have others.
pub mod menus {
    use super::{Domain, Key, KeyboardShortcut, Modifiers, OperationMenu, RightClick};

    /// Keys that open a menu.
    ///
    /// # Arguments
    ///
    /// * `modifiers` - The ones to hold.
    /// * `key` - The one to press.
    const fn key(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
        KeyboardShortcut::new(modifiers, key)
    }

    /// Shapes to start from. They are in the window that adds a mesh, not in the bar, and have a setting `at`
    /// for where they go: `center`, `turn` in degrees, `scale` and `stretch`.
    pub const ADD: OperationMenu =
        OperationMenu::new("modeling.add", "Add", 0).opened_with(&[key(Modifiers::SHIFT, Key::A)]);

    pub const SELECT: OperationMenu = OperationMenu::new("modeling.select", "Selection", 10);
    /// What goes along the edges.
    pub const SELECT_LOOPS: OperationMenu =
        OperationMenu::new("modeling.select_loops", "Loops", 30).inside(&SELECT);
    pub const SIMILAR: OperationMenu = OperationMenu::new("modeling.similar", "Select similar", 40)
        .opened_with(&[key(Modifiers::SHIFT, Key::G)])
        .inside(&SELECT);
    pub const SELECT_BY: OperationMenu =
        OperationMenu::new("modeling.select_by", "Select by trait", 41).inside(&SELECT);
    /// What leaves out a part of the mesh.
    pub const SELECT_SOME: OperationMenu =
        OperationMenu::new("modeling.select_some", "Select a part", 42).inside(&SELECT);

    /// What is done to whole objects.
    pub const OBJECT: OperationMenu = OperationMenu::new("modeling.object", "Object", 20);
    /// What puts whole objects somewhere.
    pub const ALIGN_OBJECTS: OperationMenu =
        OperationMenu::new("modeling.align_objects", "Align", 15)
            .opened_with(&[key(Modifiers::SHIFT, Key::S)])
            .inside(&OBJECT)
            .at_right_click(RightClick::new(24));
    /// Where the cursor goes, from the objects.
    pub const CURSOR_OF_OBJECTS: OperationMenu =
        OperationMenu::new("modeling.cursor_of_objects", "Place the cursor", 20)
            .inside(&ALIGN_OBJECTS);

    /// What is not only for one kind of elements.
    pub const MESH: OperationMenu = OperationMenu::new("modeling.mesh", "Mesh", 20);
    /// What moves the selection and changes its shape, whatever is around.
    pub const TRANSFORM: OperationMenu =
        OperationMenu::new("modeling.transform", "Transform", 10).inside(&MESH);
    pub const MIRROR: OperationMenu = OperationMenu::new("modeling.mirror", "Mirror", 11)
        .opened_with(&[key(Modifiers::COMMAND, Key::M)])
        .inside(&MESH)
        .at_right_click(RightClick::new(70).only_for(&[Domain::Vertex]));
    pub const ALIGN: OperationMenu = OperationMenu::new("modeling.align", "Align", 12)
        .opened_with(&[key(Modifiers::SHIFT, Key::S)])
        .inside(&MESH)
        .at_right_click(RightClick::new(71).only_for(&[Domain::Vertex]));
    /// Where the cursor goes.
    pub const CURSOR: OperationMenu =
        OperationMenu::new("modeling.cursor", "Place the cursor", 20).inside(&ALIGN);
    pub const EXTRUDE: OperationMenu = OperationMenu::new("modeling.extrude", "Extrude", 21)
        .opened_with(&[key(Modifiers::ALT, Key::E)])
        .inside(&MESH);
    pub const MERGE: OperationMenu = OperationMenu::new("modeling.merge", "Merge", 30)
        .opened_with(&[key(Modifiers::NONE, Key::M)])
        .inside(&MESH)
        .at_right_click(RightClick::new(80).only_for(&[Domain::Vertex]));
    /// Where light sees that faces look.
    pub const NORMALS: OperationMenu = OperationMenu::new("modeling.normals", "Normals", 50)
        .opened_with(&[key(Modifiers::ALT, Key::N)])
        .inside(&MESH)
        .at_right_click(RightClick::new(50).only_for(&[Domain::Face]));
    pub const SET_NORMALS: OperationMenu =
        OperationMenu::new("modeling.set_normals", "Adjust the normals", 20).inside(&NORMALS);
    pub const SET_STRENGTH: OperationMenu =
        OperationMenu::new("modeling.set_strength", "Set the strength", 20).inside(&SET_NORMALS);
    pub const SELECT_STRENGTH: OperationMenu =
        OperationMenu::new("modeling.select_strength", "Select by strength", 21)
            .inside(&SET_NORMALS);
    /// What the elements keep for the other tools and for games.
    pub const DATA: OperationMenu = OperationMenu::new("modeling.data", "Data", 51).inside(&MESH);
    pub const SORT: OperationMenu =
        OperationMenu::new("modeling.sort", "Sort the elements", 20).inside(&DATA);
    pub const SHOW: OperationMenu =
        OperationMenu::new("modeling.show", "Show and hide", 60).inside(&MESH);
    pub const CLEAN: OperationMenu =
        OperationMenu::new("modeling.clean", "Clean up", 61).inside(&MESH);
    pub const DELETE: OperationMenu = OperationMenu::new("modeling.delete", "Delete", 70)
        .opened_with(&[
            key(Modifiers::NONE, Key::X),
            key(Modifiers::NONE, Key::Delete),
        ])
        .inside(&MESH)
        .at_right_click(RightClick::new(91));
    /// What removes elements without a hole.
    pub const DISSOLVE: OperationMenu =
        OperationMenu::new("modeling.dissolve", "Dissolve", 20).inside(&DELETE);

    pub const VERTEX: OperationMenu = OperationMenu::new("modeling.vertex", "Vertex", 30);
    pub const GROUPS: OperationMenu =
        OperationMenu::new("modeling.groups", "Groups of vertices", 51)
            .opened_with(&[key(Modifiers::COMMAND, Key::G)])
            .inside(&VERTEX);

    pub const EDGE: OperationMenu = OperationMenu::new("modeling.edge", "Edge", 40)
        .opened_with(&[key(Modifiers::COMMAND, Key::E)]);
    /// What edges keep for the other tools.
    pub const MARKS: OperationMenu = OperationMenu::new("modeling.marks", "Marks and creases", 40)
        .inside(&EDGE)
        .at_right_click(RightClick::new(50).only_for(&[Domain::Edge]));
    /// What changes the shape of loops of edges.
    pub const LOOPS: OperationMenu = OperationMenu::new("modeling.loops", "Loops", 41)
        .inside(&EDGE)
        .at_right_click(RightClick::new(51).only_for(&[Domain::Edge]));

    pub const FACE: OperationMenu = OperationMenu::new("modeling.face", "Face", 50)
        .opened_with(&[key(Modifiers::COMMAND, Key::F)]);

    /// How images go over the faces.
    pub const UV: OperationMenu = OperationMenu::new("modeling.uv", "UV", 60)
        .opened_with(&[key(Modifiers::NONE, Key::U)])
        .at_right_click(RightClick::new(51).only_for(&[Domain::Face]));
}
