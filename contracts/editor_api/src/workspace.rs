use crate::Place;
use serde::{Deserialize, Serialize};
use ui_kit::Icon;

/// Panels arranged for a task, such as modeling. The user goes from one to another with the
/// button at the start of the toolbar, and each one keeps its own arrangement.
///
/// ```
/// # use editor_api::{Place, Workspace};
/// # use editor_api::ui_kit::Icon;
/// Workspace::new("paint", "Painting", Icon::Texture)
///     .order(30)
///     .panel("paint.view", Place::Center)
///     .wide_panel("paint.image", Place::Left, 600.0)
///     .split_panel("paint.brushes", Place::Below("paint.image"), 0.3)
///     .panel("asset.browser", Place::Bottom);
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    /// A stable name. The arrangement of the panels is saved with it.
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    /// See [`Workspace::group`].
    pub group: WorkspaceGroup,
    /// In its group, the one with the smallest number comes first. The first one of all is
    /// the one that a new user sees.
    pub order: i32,
    /// The user can open the others from the menu.
    pub panels: Vec<PlacedPanel>,
    /// See [`Workspace::with_common_panels`].
    pub has_common_panels: bool,
    /// See [`Workspace::with_own_tools`].
    pub has_own_tools: bool,
    /// See [`Workspace::with_common_actions`].
    pub has_common_actions: bool,
    /// See [`Workspace::with_tools_of`].
    pub tools_of: Option<&'static str>,
    /// See [`Workspace::with_own_play`].
    pub has_own_play: bool,
}

/// What the user does in a workspace. The list of the workspaces has a column for each one, in
/// this order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum WorkspaceGroup {
    /// Puts the game together, such as its scenes.
    Game,
    /// Makes what the game shows, such as meshes, textures and animations.
    #[default]
    Creation,
    /// Tries the game, and looks at what it does.
    Test,
}

impl WorkspaceGroup {
    /// What the user reads above the column, in English.
    pub fn label(self) -> &'static str {
        match self {
            Self::Game => "Game",
            Self::Creation => "Creation",
            Self::Test => "Test",
        }
    }
}

/// Where a panel is until the user moves it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedPanel {
    pub id: &'static str,
    pub place: Place,
    /// `None` for the usual one.
    pub size: Option<Size>,
}

/// Width of a panel, or height of one that is below others.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Size {
    /// The same whatever the window, in points.
    Points(f32),
    /// From 0 to 1, of the room that it takes a part of.
    Share(f32),
}

impl Workspace {
    /// A tab without any panel.
    ///
    /// # Arguments
    ///
    /// * `id` - A stable name, prefixed by the plugin.
    /// * `label` - What the user reads.
    /// * `icon` - The icon beside the label.
    pub fn new(id: &'static str, label: &'static str, icon: Icon) -> Self {
        Self {
            id,
            label,
            icon,
            group: WorkspaceGroup::default(),
            order: 100,
            panels: Vec::new(),
            has_common_panels: false,
            has_own_tools: false,
            has_common_actions: false,
            tools_of: None,
            has_own_play: false,
        }
    }

    /// Chooses the column of the list where the workspace is.
    ///
    /// # Arguments
    ///
    /// * `group` - What the user does in it. It is [`WorkspaceGroup::Creation`] for those that do
    ///   not choose.
    pub fn group(mut self, group: WorkspaceGroup) -> Self {
        self.group = group;
        self
    }

    /// Chooses where the workspace is in its group.
    ///
    /// # Arguments
    ///
    /// * `order` - The workspaces go from the smallest number to the largest. It is 100 for those
    ///   that do not choose.
    pub fn order(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    /// Shows a panel, of this plugin or of another one. Those at the same place share it
    /// with tabs, and the first one is in front.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the panel.
    /// * `place` - Where to put it.
    pub fn panel(mut self, id: &'static str, place: Place) -> Self {
        let size = None;
        self.panels.push(PlacedPanel { id, place, size });
        self
    }

    /// Shows a panel as [`panel`](Self::panel) does, with the size that its place gets.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the panel.
    /// * `place` - Where to put it.
    /// * `size` - The size, in points.
    pub fn wide_panel(mut self, id: &'static str, place: Place, size: f32) -> Self {
        let size = Some(Size::Points(size));
        self.panels.push(PlacedPanel { id, place, size });
        self
    }

    /// Shows a panel as [`panel`](Self::panel) does, with the share of the room that
    /// its place gets. It stays the same when the window changes.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the panel.
    /// * `place` - Where to put it.
    /// * `share` - The share, from 0 to 1.
    pub fn split_panel(mut self, id: &'static str, place: Place, share: f32) -> Self {
        let size = Some(Size::Share(share));
        self.panels.push(PlacedPanel { id, place, size });
        self
    }

    /// Shows every panel registered with
    /// [`EditorRegistrar::panel`](crate::EditorRegistrar::panel), whatever its plugin.
    pub fn with_common_panels(mut self) -> Self {
        self.has_common_panels = true;
        self
    }

    /// Turns off the tools and the actions that are not for this workspace, with their
    /// shortcuts. For one that does not edit the objects of the scene, and has its own use
    /// of the same keys.
    pub fn with_own_tools(mut self) -> Self {
        self.has_own_tools = true;
        self
    }

    /// Keeps the actions on objects, such as Delete, along with [its own
    /// tools](Self::with_own_tools).
    pub fn with_common_actions(mut self) -> Self {
        self.has_common_actions = true;
        self
    }

    /// Has the tools and the actions made for another workspace, along with [its
    /// own](Self::with_own_tools).
    ///
    /// # Arguments
    ///
    /// * `workspace` - The id of the other one.
    pub fn with_tools_of(mut self, workspace: &'static str) -> Self {
        self.tools_of = Some(workspace);
        self.with_own_tools()
    }

    /// Hides the button of the window that starts the game. For one whose panels start games
    /// by themselves, with a [`Party`](crate::Party).
    pub fn with_own_play(mut self) -> Self {
        self.has_own_play = true;
        self
    }

    /// The panel that the others are around, if there is one.
    pub fn center(&self) -> Option<&'static str> {
        let mut panels = self.panels.iter();
        let center = panels.find(|panel| panel.place == Place::Center)?;
        Some(center.id)
    }

    /// Whether something made for a workspace, such as a tool or a part of the toolbar, can
    /// be used in this one.
    ///
    /// # Arguments
    ///
    /// * `tool_of` - The workspace that it is made for. `None` for all of them.
    pub fn uses(&self, tool_of: Option<&str>) -> bool {
        tool_of.map_or(!self.has_own_tools, |workspace| {
            workspace == self.id || self.tools_of == Some(workspace)
        })
    }

    /// Whether an action can be used in this workspace.
    ///
    /// # Arguments
    ///
    /// * `action_of` - The workspace that it is made for. `None` for all of them.
    pub fn uses_action(&self, action_of: Option<&str>) -> bool {
        self.uses(action_of) || action_of.is_none() && self.has_common_actions
    }
}
