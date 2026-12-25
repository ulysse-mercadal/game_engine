use crate::Action;
use egui::{Id, KeyboardShortcut};
use engine_api::Command;
use engine_api::ecs::{Value, value_of};
use std::path::PathBuf;

/// Changes that a panel asks for. They are made once every panel is drawn, and can be
/// undone.
#[derive(Default)]
pub struct Commands {
    requests: Vec<Request>,
    actions: Vec<ActionRequest>,
    shown_actions: Vec<ActionRequest>,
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

/// An [`Action`] that a panel asks for.
#[derive(Clone, Debug)]
pub struct ActionRequest {
    /// The one of the action.
    pub id: &'static str,
    /// Or why they cannot be read.
    pub settings: Result<Value, String>,
    /// See [`Commands::act_during`].
    pub gesture: Option<Id>,
    /// See [`Commands::act_as`].
    pub label: Option<String>,
    /// See [`Commands::act_late`].
    pub is_late: bool,
}

impl ActionRequest {
    /// Asks for an action.
    ///
    /// # Arguments
    ///
    /// * `action` - What to do, with its settings.
    /// * `gesture` - The one that it is a part of, if any.
    pub fn new<A: Action>(action: &A, gesture: Option<Id>) -> Self {
        Self {
            id: A::ID,
            settings: value_of(action),
            gesture,
            label: None,
            is_late: false,
        }
    }
}

impl Commands {
    /// Does an action, as the menus and an AI do. It comes after the other changes of the same
    /// frame. It can be the one of another plugin that shares its type.
    ///
    /// # Arguments
    ///
    /// * `action` - What to do, with its settings.
    pub fn act<A: Action>(&mut self, action: &A) {
        self.request(ActionRequest::new(action, None));
    }

    /// Does an action that was prepared earlier, such as the one of a line of a menu.
    ///
    /// # Arguments
    ///
    /// * `request` - The action, with its settings.
    pub fn request(&mut self, request: ActionRequest) {
        self.actions.push(request);
    }

    /// Does an action, like [`Commands::act`], for what the user asked for earlier, once it is computed. It waits for the end of the
    /// actions that are being run, when what the user asks for meanwhile is refused.
    ///
    /// # Arguments
    ///
    /// * `action` - What to do, with its settings. It has to fail if what it is for changed.
    pub fn act_late<A: Action>(&mut self, action: &A) {
        self.actions.push(ActionRequest {
            is_late: true,
            ..ActionRequest::new(action, None)
        });
    }

    /// The same with another name in the list of changes, when the user knows it as something more
    /// precise.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads, already translated.
    /// * `action` - What to do, with its settings.
    pub fn act_as<A: Action>(&mut self, label: impl Into<String>, action: &A) {
        self.actions.push(ActionRequest {
            label: Some(label.into()),
            ..ActionRequest::new(action, None)
        });
    }

    /// The same for as long as the mouse is held, see [`Commands::drag`]. Each one is done on what
    /// the one before changed, so it must set a value and not add to it.
    ///
    /// # Arguments
    ///
    /// * `gesture` - Usually the id of the widget. What has the same one is undone together.
    /// * `action` - What to do, with its settings.
    pub fn act_during<A: Action>(&mut self, gesture: Id, action: &A) {
        let request = ActionRequest::new(action, Some(gesture));
        self.actions.push(request);
    }

    /// Shows what an action would change, like [`Commands::hold`]: for as long as the panel asks for
    /// it at each frame, and always from the scene without it. Once the user accepts it, the panel
    /// asks for the same one with [`Commands::act`]. This is for a gesture whose action adds to what
    /// is there, such as an extrusion.
    ///
    /// # Arguments
    ///
    /// * `action` - What to show, with its settings.
    pub fn preview_act<A: Action>(&mut self, action: &A) {
        self.shown_actions.push(ActionRequest::new(action, None));
    }

    /// Takes the actions to show, for the editor.
    pub fn take_shown_actions(&mut self) -> Vec<ActionRequest> {
        std::mem::take(&mut self.shown_actions)
    }

    /// Whether an action was asked for, for the editor.
    pub fn has_actions(&self) -> bool {
        !self.actions.is_empty()
    }

    /// Takes the actions that were asked for, for the editor.
    pub fn take_actions(&mut self) -> Vec<ActionRequest> {
        std::mem::take(&mut self.actions)
    }

    /// Changes the scene, as something that the user can undo.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads when they undo it.
    /// * `command` - The change.
    pub fn run(&mut self, label: impl Into<String>, command: impl Command + 'static) {
        self.push(label.into(), None, Box::new(command));
    }

    /// Changes the scene for as long as the mouse is held, such as with a slider. All
    /// the changes with the same gesture are undone together.
    ///
    /// # Arguments
    ///
    /// * `gesture` - What holds the mouse, usually the id of the widget.
    /// * `label` - What the user reads when they undo it.
    /// * `command` - The change.
    pub fn drag(&mut self, gesture: Id, label: impl Into<String>, command: impl Command + 'static) {
        self.push(label.into(), Some(gesture), Box::new(command));
    }

    /// Shows something without changing the scene, as far as the user knows: it cannot be
    /// undone, and there is nothing more to save. For the moment of an animation, or for what
    /// a change would do before the user accepts it. The panel takes it back by itself.
    ///
    /// Previews are made before the changes of the same frame.
    ///
    /// # Arguments
    ///
    /// * `command` - What shows it.
    pub fn preview(&mut self, command: impl Command + 'static) {
        self.previews.push(Box::new(command));
    }

    /// Shows something like [`preview`](Self::preview), for as long as the panel asks
    /// for it at each frame, always from the scene without it. Then the editor takes it
    /// back by itself, and also before the scene is saved, played, or changed by
    /// something else. So a gesture that is interrupted leaves nothing behind.
    ///
    /// # Arguments
    ///
    /// * `command` - What shows it.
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
    ///
    /// # Arguments
    ///
    /// * `shortcut` - The shortcut.
    pub fn hold_shortcut(&mut self, shortcut: KeyboardShortcut) {
        if let HeldShortcuts::These(shortcuts) = &mut self.held {
            shortcuts.push(shortcut);
        }
    }

    /// What panels keep, for the editor.
    pub fn take_held_shortcuts(&mut self) -> HeldShortcuts {
        std::mem::take(&mut self.held)
    }

    /// Opens another scene, once the user decided what to do with the changes of this
    /// one.
    ///
    /// # Arguments
    ///
    /// * `path` - The file, from the folder of the project.
    pub fn open_scene(&mut self, path: impl Into<PathBuf>) {
        self.scene = Some(path.into());
    }

    /// The scene to open, for the editor.
    pub fn take_scene(&mut self) -> Option<PathBuf> {
        self.scene.take()
    }

    /// Goes to another [`Workspace`](crate::Workspace). Used to edit there what the
    /// user chose here.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the workspace.
    pub fn open_workspace(&mut self, id: &'static str) {
        self.workspace = Some(id);
    }

    /// The workspace to open, for the editor.
    pub fn take_workspace(&mut self) -> Option<&'static str> {
        self.workspace.take()
    }

    /// Tells that files of the project were replaced or added, for what comes from them
    /// to be read again.
    ///
    /// # Arguments
    ///
    /// * `paths` - The files, from the folder of the project.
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

    /// Adds a change to those to do.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads when they undo it.
    /// * `gesture` - What holds the mouse, if anything does.
    /// * `command` - The change.
    fn push(&mut self, label: String, gesture: Option<Id>, command: Box<dyn Command>) {
        self.requests.push(Request {
            label,
            gesture,
            command,
        });
    }
}

impl HeldShortcuts {
    /// Whether a panel keeps this shortcut for itself.
    ///
    /// # Arguments
    ///
    /// * `shortcut` - The shortcut.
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
