use crate::{Commands, FilePicker, Looks, Messages, Selection, Thumbnails, View, WorldView};
use egui::Ui;
use engine_api::ecs::{ComponentStats, SystemStats};
use engine_api::{Extensions, ResourceMap};
use std::time::Duration;
use ui_kit::Icon;

/// A part of the window, that the user can move and close.
///
/// It is created again when its plugin is reloaded. Never put a type of the plugin in
/// the memory of egui: it would outlive the plugin, and the next version could have
/// another one with the same name.
pub trait Panel: Send {
    fn title(&self) -> &str;

    /// In front of the title.
    fn icon(&self) -> Icon;

    /// Without a margin, for a panel that is a picture.
    fn is_full(&self) -> bool {
        false
    }

    /// Whether files that are dropped on the window are for this panel, which is then shown.
    /// See [`FilePicker::take_dropped`].
    fn takes_files(&self) -> bool {
        false
    }

    /// Called at each frame where the panel is visible.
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

/// What the last frame cost.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    /// Time that the last frame took to run the systems.
    pub update: Duration,
    /// To draw the panels.
    pub panels: Duration,
    /// To prepare the images of the scene, without what the graphics card does.
    pub render: Duration,
    pub systems: Vec<SystemStats>,
    pub components: Vec<ComponentStats>,
}
