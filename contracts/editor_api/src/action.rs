use crate::{Commands, Selection, Workspace, WorldView};
use egui::KeyboardShortcut;
use engine_api::{Extensions, ResourceMap};
use ui_kit::Icon;

/// Something that the user can do from the menu "Scene", or with a shortcut.
#[derive(Clone, Debug)]
pub struct Action {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Option<Icon>,
    /// Ignored while the user writes. One that is for the current workspace comes before the
    /// others.
    pub shortcut: Option<KeyboardShortcut>,
    /// The only one where it works, by id. `None` for all those
    /// that do not have [their own tools](crate::Workspace::with_own_tools).
    pub workspace: Option<&'static str>,
    /// Whether it means something now.
    pub is_enabled: fn(&ActionContext) -> bool,
    pub run: fn(&mut ActionContext),
}

pub struct ActionContext<'a> {
    pub world: WorldView<'a>,
    pub commands: &'a mut Commands,
    pub selection: &'a mut Selection,
    /// See [`PanelContext::extensions`](crate::PanelContext::extensions).
    pub extensions: &'a Extensions,
    /// See [`PanelContext::session`](crate::PanelContext::session).
    pub session: &'a mut ResourceMap,
    /// The current one.
    pub workspace: &'a Workspace,
}
