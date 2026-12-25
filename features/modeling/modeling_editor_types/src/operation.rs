use crate::KeptSettings;
use edit_mesh_types::Domain;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers};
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
    /// While the mouse is over the view, and the user edits a mesh.
    pub shortcuts: Vec<KeyboardShortcut>,
    /// Starts with a click while these keys are held. The operation needs a
    /// [`target`](Self::target).
    pub click: Option<Modifiers>,
    /// Only while the user selects these elements.
    pub selects: Option<Domain>,
    /// The settings that are not the usual ones.
    pub preset: Vec<(&'static str, Value)>,
    /// Whether the user moves the mouse to choose the settings, then clicks.
    pub follows_mouse: bool,
    /// What gives a value to one of the settings when it starts.
    pub target: Option<Target>,
}

/// What an operation works on, apart from the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// This setting gets the number of the edge under the mouse. While the mouse moves, the
    /// user sees what the operation would do, and it only starts with a click.
    Edge(&'static str),
    /// This setting gets the number of the vertex under the mouse.
    Vertex(&'static str),
}

/// Operations that are together in the bar and in the menu of the view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationMenu {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// The one with the smallest number comes first.
    pub order: i32,
    /// They open it under the mouse.
    pub shortcuts: &'static [KeyboardShortcut],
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
            shortcuts: Vec::new(),
            click: None,
            selects: None,
            preset: Vec::new(),
            follows_mouse: false,
            target: None,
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

    /// See [`click`](Self::click).
    ///
    /// # Arguments
    ///
    /// * `modifiers` - The keys to hold during the click.
    #[must_use]
    pub fn clicked_with(mut self, modifiers: Modifiers) -> Self {
        self.click = Some(modifiers);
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
}

/// The usual menus. Plugins can have others.
pub mod menus {
    use super::{Key, KeyboardShortcut, Modifiers, OperationMenu};

    pub const ADD: OperationMenu = OperationMenu {
        id: "modeling.add",
        label: "Add",
        order: 0,
        shortcuts: &[KeyboardShortcut::new(Modifiers::SHIFT, Key::A)],
    };
    pub const SELECT: OperationMenu = OperationMenu {
        id: "modeling.select",
        label: "Select",
        order: 10,
        shortcuts: &[],
    };
    pub const MESH: OperationMenu = OperationMenu {
        id: "modeling.mesh",
        label: "Mesh",
        order: 20,
        shortcuts: &[],
    };
    pub const VERTEX: OperationMenu = OperationMenu {
        id: "modeling.vertex",
        label: "Vertices",
        order: 30,
        shortcuts: &[],
    };
    pub const EDGE: OperationMenu = OperationMenu {
        id: "modeling.edge",
        label: "Edges",
        order: 40,
        shortcuts: &[KeyboardShortcut::new(Modifiers::COMMAND, Key::E)],
    };
    pub const FACE: OperationMenu = OperationMenu {
        id: "modeling.face",
        label: "Faces",
        order: 50,
        shortcuts: &[KeyboardShortcut::new(Modifiers::COMMAND, Key::F)],
    };
    pub const DELETE: OperationMenu = OperationMenu {
        id: "modeling.delete",
        label: "Delete",
        order: 60,
        shortcuts: &[
            KeyboardShortcut::new(Modifiers::NONE, Key::X),
            KeyboardShortcut::new(Modifiers::NONE, Key::Delete),
        ],
    };
    pub const MERGE: OperationMenu = OperationMenu {
        id: "modeling.merge",
        label: "Merge",
        order: 70,
        shortcuts: &[KeyboardShortcut::new(Modifiers::NONE, Key::M)],
    };
}
