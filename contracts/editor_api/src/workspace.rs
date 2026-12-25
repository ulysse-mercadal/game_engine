use crate::Place;
use serde::{Deserialize, Serialize};
use ui_kit::Icon;

/// Panels arranged for a task, such as modeling. The user goes from one to another with the
/// tabs at the top of the window, and each one keeps its own arrangement.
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
    /// The one with the smallest number comes first, and is the one that a new user sees.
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
    pub fn new(id: &'static str, label: &'static str, icon: Icon) -> Self {
        Self {
            id,
            label,
            icon,
            order: 100,
            panels: Vec::new(),
            has_common_panels: false,
            has_own_tools: false,
            has_common_actions: false,
            tools_of: None,
            has_own_play: false,
        }
    }

    pub fn order(mut self, order: i32) -> Self {
        self.order = order;
        self
    }

    /// Shows a panel, of this plugin or of another one. Those at the same place share it
    /// with tabs, and the first one is in front.
    pub fn panel(mut self, id: &'static str, place: Place) -> Self {
        let size = None;
        self.panels.push(PlacedPanel { id, place, size });
        self
    }

    /// Same as [`panel`](Self::panel), with the size that its place gets, in points.
    pub fn wide_panel(mut self, id: &'static str, place: Place, size: f32) -> Self {
        let size = Some(Size::Points(size));
        self.panels.push(PlacedPanel { id, place, size });
        self
    }

    /// Same as [`panel`](Self::panel), with the share of the room that its place gets, from 0
    /// to 1. It stays the same when the window changes.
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

    /// Has the tools and the actions made for another workspace, by id, along with
    /// [its own](Self::with_own_tools).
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

    /// Whether something made for a workspace, or for all of them, can be used in this one.
    pub fn uses(&self, tool_of: Option<&str>) -> bool {
        tool_of.map_or(!self.has_own_tools, |workspace| {
            workspace == self.id || self.tools_of == Some(workspace)
        })
    }

    /// The same as [`uses`](Self::uses), for an action.
    pub fn uses_action(&self, action_of: Option<&str>) -> bool {
        self.uses(action_of) || action_of.is_none() && self.has_common_actions
    }
}
