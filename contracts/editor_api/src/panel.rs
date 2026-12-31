use crate::{
    Commands, FilePicker, Looks, Messages, Party, Selection, Stats, Thumbnails, View, Workspace,
    WorldView,
};
use egui::{Context, KeyboardShortcut, Ui};
use engine_api::{Extensions, ResourceMap};
use ui_kit::Icon;

/// A part of the window, that the user can move and close.
///
/// It is created again when its plugin is reloaded. Never put a type of the plugin in
/// the memory of egui: it would outlive the plugin, and the next version could have
/// another one with the same name.
pub trait Panel: Send {
    /// What the user reads on the tab of the panel.
    fn title(&self) -> &str;

    /// In front of the title.
    fn icon(&self) -> Icon;

    /// Without a margin, for a panel that is a picture.
    fn is_full(&self) -> bool {
        false
    }

    /// Whether the panel still shows all it does in a narrow column, with icons only. The user can make the column on
    /// the left narrow then.
    fn can_be_narrow(&self) -> bool {
        false
    }

    /// Whether files that are dropped on the window are for this panel, which is then shown.
    /// See [`FilePicker::take_dropped`].
    fn takes_files(&self) -> bool {
        false
    }

    /// The keys that the panel uses while the mouse is over it. The menus do not get them then,
    /// so that the same key can delete an object or what the panel shows. Asked at each frame.
    fn shortcuts(&self) -> Vec<KeyboardShortcut> {
        Vec::new()
    }

    /// The user is in the middle of something that no shortcut of the menus may interrupt, such
    /// as moving what they did not accept yet: undoing or saving would mix both.
    fn is_busy(&self) -> bool {
        false
    }

    /// Goes on with what the panel started, such as a copy in the background. Called at each frame
    /// where it is not visible.
    ///
    /// # Arguments
    ///
    /// * `window` - The window.
    /// * `ctx` - What the panel can read and change.
    fn follow(&mut self, window: &Context, ctx: &mut PanelContext) {
        _ = (window, ctx);
    }

    /// Draws the panel. Called at each frame where it is visible.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `ctx` - What the panel can read and change.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext);
}

/// Everything a panel has access to.
pub struct PanelContext<'a> {
    pub world: WorldView<'a>,
    pub commands: &'a mut Commands,
    pub selection: &'a mut Selection,
    /// Image of the scene, for panels that show one.
    pub view: &'a mut View,
    pub stats: &'a Stats,
    pub messages: &'a mut Messages,
    pub looks: &'a Looks,
    /// What other plugins of the editor plugged into the extension points of this one.
    pub extensions: &'a Extensions,
    /// What the user chose since the editor is open, shared by every panel, such as the
    /// current tool. A value that plugins share is a resource of a `_types` crate. The
    /// others are lost when their plugin is reloaded.
    pub session: &'a mut ResourceMap,
    pub files: &'a mut FilePicker,
    pub thumbnails: &'a mut Thumbnails,
    /// Name of the scene.
    pub scene: &'a str,
    pub game: GameState,
    /// Games that run next to the scene, to try it with several players.
    pub party: Party<'a>,
    /// The current one.
    pub workspace: &'a Workspace,
}

/// What the game does inside the editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameState {
    /// The user edits the scene.
    #[default]
    Stopped,
    Running,
    Paused,
}
