use editor_api::egui::KeyboardShortcut;
use editor_api::ui_kit::Icon;
use engine_api::Extensions;
use sculpt_types::{SculptEdit, SculptInput};

engine_api::extension_point! {
    /// What changes a whole sculpture at once.
    pub SculptCommands("sculpt.commands"): SculptCommand
}

/// Commands that are shown together, in a menu over the view and beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandMenu {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    /// The one with the smallest number comes first.
    pub order: i32,
}

/// What the sculpture becomes. If that needs something that is not there, such as a face to point at, it is a sentence that
/// says so, to translate.
pub type CommandChange = fn(&SculptInput) -> Result<SculptEdit, &'static str>;

/// What a command starts from. Those of the same kind follow each other in their menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommandKind {
    /// It does the same to all of the mesh.
    Whole,
    /// It changes a little what is there.
    Adjust,
    /// It starts again from something else, such as the shape of the mesh.
    New,
    /// It starts again from chance.
    Chance,
    /// It takes a part of the mesh away, or copies it.
    Take,
}

/// A change of a whole sculpture, such as the opposite of its mask.
#[derive(Clone, Copy, Debug)]
pub struct SculptCommand {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    pub menu: CommandMenu,
    pub kind: CommandKind,
    /// The one with the smallest number comes first in its kind.
    pub order: i32,
    /// While the mouse is over the view.
    pub shortcut: Option<KeyboardShortcut>,
    /// Whether [`tolerance`](SculptInput::tolerance) counts for it.
    pub uses_tolerance: bool,
    pub change: CommandChange,
}

impl SculptCommand {
    /// A command without a shortcut.
    ///
    /// # Arguments
    ///
    /// * `id` - Its id.
    /// * `label` - What the user reads.
    /// * `menu` - Where it is.
    /// * `kind` - What it starts from.
    /// * `change` - What it does.
    pub const fn new(
        id: &'static str,
        label: &'static str,
        menu: CommandMenu,
        kind: CommandKind,
        change: CommandChange,
    ) -> Self {
        Self {
            id,
            label,
            menu,
            kind,
            order: 0,
            shortcut: None,
            uses_tolerance: false,
            change,
        }
    }

    /// The same, with a shortcut.
    ///
    /// # Arguments
    ///
    /// * `shortcut` - The keys.
    pub const fn with(self, shortcut: KeyboardShortcut) -> Self {
        Self {
            shortcut: Some(shortcut),
            ..self
        }
    }
}

/// Every command, by menu, the first one to show first.
///
/// # Arguments
///
/// * `extensions` - What the plugins provide.
pub fn sculpt_commands(extensions: &Extensions) -> Vec<SculptCommand> {
    let all = extensions.get::<SculptCommands>();
    let mut all: Vec<_> = all.filter_map(|command| command.call(|it| *it)).collect();
    all.sort_by_key(|it| (it.menu.order, it.menu.id, it.kind, it.order, it.id));
    all
}
