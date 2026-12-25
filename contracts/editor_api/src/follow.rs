use crate::WorldView;
use engine_api::ecs::Entity;
use engine_api::{Command, ResourceMap};

engine_api::extension_point! {
    /// What goes along with the changes that the user makes.
    pub ChangeFollowers("editor.change_followers"): dyn ChangeFollower
}

/// Adds something to the changes of every panel and tool, such as the keys of an animation. It
/// is undone with them.
pub trait ChangeFollower: Send + Sync {
    /// Called just before a change. What it returns is called just after.
    ///
    /// # Arguments
    ///
    /// * `change` - The change.
    fn watch(&self, change: &UserChange) -> Option<Follow>;
}

pub struct UserChange<'a> {
    /// Before the change.
    pub world: WorldView<'a>,
    /// The one of the panels.
    pub session: &'a ResourceMap,
    /// Those that change.
    pub entities: &'a [Entity],
    /// Whether a panel is on the screen, or behind a tab there.
    pub is_panel_open: &'a dyn Fn(&str) -> bool,
}

engine_api::extension_point! {
    /// What the scene shows for a moment, without really having it.
    pub Previewers("editor.previewers"): dyn Previewer
}

/// Knows how to hide what was shown with [`Commands::preview`](crate::Commands::preview), or by
/// a system. The editor does it before it saves the scene or starts the game.
pub trait Previewer: Send + Sync {
    /// The commands that leave the scene as it really is.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene as it is now.
    fn take_back(&self, world: WorldView) -> Vec<Box<dyn Command>>;
}

/// Sees the world once it has changed, and returns what to add.
pub type Follow = Box<dyn FnOnce(WorldView) -> Vec<Box<dyn Command>>>;
