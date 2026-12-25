use egui::{Id, KeyboardShortcut};
use engine_api::Command;
use std::path::PathBuf;

/// Changes that a panel asks for. They are made once every panel is drawn, and can be
/// undone.
#[derive(Default)]
pub struct Commands {
    requests: Vec<Request>,
    previews: Vec<Box<dyn Command>>,
    kept: Vec<Box<dyn Command>>,
    scene: Option<PathBuf>,
    changed_files: Vec<String>,
    workspace: Option<&'static str>,
    held: HeldShortcuts,
}

/// The shortcuts that a panel keeps for itself, instead of the editor.
#[derive(Clone, Debug, PartialEq)]
pub enum HeldShortcuts {
    These(Vec<KeyboardShortcut>),
    All,
}

pub struct Request {
    /// What the user sees in the menu, such as "Rename".
    pub label: String,
    /// See [`Commands::drag`].
    pub gesture: Option<Id>,
    pub command: Box<dyn Command>,
}

impl Commands {
    pub fn run(&mut self, label: impl Into<String>, command: impl Command + 'static) {
        self.push(label.into(), None, Box::new(command));
    }

    /// For a change that goes on for as long as the mouse is held, such as a slider.
    /// All the commands with the same `gesture`, usually the id of the widget, are
    /// undone together.
    pub fn drag(&mut self, gesture: Id, label: impl Into<String>, command: impl Command + 'static) {
        self.push(label.into(), Some(gesture), Box::new(command));
    }

    /// Shows something without changing the scene, as far as the user knows: it cannot be
    /// undone, and there is nothing more to save. For the moment of an animation, or for what
    /// a change would do before the user accepts it. The panel takes it back by itself.
    ///
    /// Previews are made before the changes of the same frame.
    pub fn preview(&mut self, command: impl Command + 'static) {
        self.previews.push(Box::new(command));
    }

    /// The same for as long as the panel asks for it at each frame, always from the scene without
    /// it. Then the editor takes it back by itself, and also before the scene is saved, played,
    /// or changed by something else. So a gesture that is interrupted leaves nothing behind.
    pub fn hold(&mut self, command: impl Command + 'static) {
        self.kept.push(Box::new(command));
    }

    /// Takes what is held, for the editor.
    pub fn take_held(&mut self) -> Vec<Box<dyn Command>> {
        std::mem::take(&mut self.kept)
    }

    /// Takes the previews, for the editor.
    pub fn take_previews(&mut self) -> Vec<Box<dyn Command>> {
        std::mem::take(&mut self.previews)
    }

    /// Keeps every shortcut of the editor for the panel until the next frame, such as the one
    /// of Undo: what the user is doing would be left half done.
    pub fn hold_shortcuts(&mut self) {
        self.held = HeldShortcuts::All;
    }

    /// Keeps a shortcut for the panel until the next frame, when it means something else there.
    pub fn hold_shortcut(&mut self, shortcut: KeyboardShortcut) {
        if let HeldShortcuts::These(shortcuts) = &mut self.held {
            shortcuts.push(shortcut);
        }
    }

    /// What panels keep, for the editor.
    pub fn take_held_shortcuts(&mut self) -> HeldShortcuts {
        std::mem::take(&mut self.held)
    }

    /// Opens another scene, once the user decided what to do with the changes of this one.
    /// `path` starts from the folder of the project.
    pub fn open_scene(&mut self, path: impl Into<PathBuf>) {
        self.scene = Some(path.into());
    }

    /// The scene to open, for the editor.
    pub fn take_scene(&mut self) -> Option<PathBuf> {
        self.scene.take()
    }

    /// Goes to another [`Workspace`](crate::Workspace), by id. Used to edit there what the user
    /// chose here.
    pub fn open_workspace(&mut self, id: &'static str) {
        self.workspace = Some(id);
    }

    /// The workspace to open, for the editor.
    pub fn take_workspace(&mut self) -> Option<&'static str> {
        self.workspace.take()
    }

    /// Tells that files of the project were replaced or added, for what comes from them to
    /// be read again. Paths start from the folder of the project.
    pub fn files_changed(&mut self, paths: impl IntoIterator<Item = String>) {
        self.changed_files.extend(paths);
    }

    /// The files that changed, for the editor.
    pub fn take_changed_files(&mut self) -> Vec<String> {
        std::mem::take(&mut self.changed_files)
    }

    /// Takes everything that was asked for, for the editor.
    pub fn take(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    fn push(&mut self, label: String, gesture: Option<Id>, command: Box<dyn Command>) {
        self.requests.push(Request {
            label,
            gesture,
            command,
        });
    }
}

impl HeldShortcuts {
    pub fn has(&self, shortcut: &KeyboardShortcut) -> bool {
        match self {
            Self::These(shortcuts) => shortcuts.contains(shortcut),
            Self::All => true,
        }
    }
}

impl Default for HeldShortcuts {
    fn default() -> Self {
        Self::These(Vec::new())
    }
}
