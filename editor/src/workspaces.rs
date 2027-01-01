use crate::Editor;
use crate::dock::Layout;
use crate::menus::Choice;
use editor_api::Workspace;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Ui};
use editor_api::ui_kit::{ChoiceGroup, grouped_choice, tr};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const NEXT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::PageDown);
pub const PREVIOUS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::PageUp);

/// Where the panels are in each workspace, by id. It is saved when the editor closes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Workspaces {
    /// Its plugin may not be there for now. `None` until the user chooses one.
    chosen: Option<String>,
    layouts: BTreeMap<String, Layout>,
}

impl Workspaces {
    /// Fixes what a damaged file could hold.
    pub fn repaired(self) -> Self {
        let layouts = self.layouts.into_iter();
        Self {
            chosen: self.chosen,
            layouts: layouts.map(|(id, it)| (id, it.repaired())).collect(),
        }
    }

    /// Where the panels of a workspace are. `None` if it was never open.
    ///
    /// # Arguments
    ///
    /// * `workspace` - The workspace.
    pub fn layout_of(&self, workspace: &Workspace) -> Option<&Layout> {
        self.layouts.get(workspace.id)
    }

    /// Where the panels of a workspace are. It is empty the first time, until
    /// `Layout::add_missing` fills it.
    ///
    /// # Arguments
    ///
    /// * `workspace` - The workspace.
    pub fn layout(&mut self, workspace: &Workspace) -> &mut Layout {
        self.layouts.entry(workspace.id.to_owned()).or_default()
    }
}

impl Editor {
    /// The current one, or the first one while its plugin is not there.
    pub(crate) fn workspace(&self) -> Arc<Workspace> {
        let known = self.panels.workspaces();
        let chosen = self.workspaces.chosen.as_deref();
        let position = known.iter().position(|it| Some(it.id) == chosen);
        known[position.unwrap_or_default()].clone()
    }

    /// Opens a workspace. Nothing changes if no plugin has it.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the workspace.
    pub(crate) fn open_workspace(&mut self, id: &str) {
        let known = self.panels.workspaces();
        if known.iter().any(|workspace| workspace.id == id) {
            self.workspaces.chosen = Some(id.to_owned());
        }
    }

    /// The id of the workspace that is some places further, back to the first one after
    /// the last one.
    ///
    /// # Arguments
    ///
    /// * `step` - How many places. Below 0, it goes back.
    pub(crate) fn workspace_after(&self, step: isize) -> &'static str {
        let known = self.panels.workspaces();
        let current = self.workspace().id;
        let position = known.iter().position(|workspace| workspace.id == current);
        let next = position.unwrap_or_default().cast_signed() + step;
        known[next.rem_euclid(known.len().cast_signed()).cast_unsigned()].id
    }

    /// Whether a panel has a place in the workspace, even behind others.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    pub(crate) fn is_panel_open(&self, panel: &str) -> bool {
        let layout = self.workspaces.layouts.get(self.workspace().id);
        layout.is_some_and(|layout| layout.is_open(panel))
    }

    /// Shows a panel that may be behind others, closed, or made for another workspace.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    pub(crate) fn show_panel(&mut self, panel: &str) {
        let workspace = self.workspace();
        if let Some(panel) = self.panels.placed(panel, &workspace) {
            let layout = self.workspaces.layout(&workspace);
            layout.show(panel, &self.panels.placed_in(&workspace));
        }
    }

    /// Removes a panel from the workspace, until the user opens it again.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    pub(crate) fn close_panel(&mut self, panel: &str) {
        let workspace = self.workspace();
        self.workspaces.layout(&workspace).close(panel);
    }

    pub(crate) fn reset_layout(&mut self) {
        let workspace = self.workspace();
        *self.workspaces.layout(&workspace) = Layout::default();
    }
}

/// The button at the start of the toolbar.
impl Editor {
    /// The name of the workspace, on a button that opens the list of the others.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    pub(crate) fn workspace_button(&mut self, ui: &mut Ui) {
        let known = self.panels.workspaces().to_vec();
        let groups: Vec<_> = known.chunk_by(|a, b| a.group == b.group).collect();
        let current = self.workspace().id;
        let position = |(index, group): (usize, &&[Arc<Workspace>])| {
            let position = group.iter().position(|it| it.id == current)?;
            Some([index, position])
        };
        let position = groups.iter().enumerate().find_map(position);
        let names = |group: &&[Arc<Workspace>]| ChoiceGroup {
            title: tr(group[0].group.label()),
            names: group.iter().map(|it| (it.icon, tr(it.label))).collect(),
        };
        let names: Vec<_> = groups.iter().map(names).collect();
        let position = position.unwrap_or_default();
        if let Some([group, index]) = grouped_choice(ui, tr("Workspace"), position, &names) {
            let chosen = Choice::Workspace(groups[group][index].id);
            self.choose_from_toolbar(ui.ctx(), chosen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::Place;
    use editor_api::ui_kit::Icon;

    #[test]
    fn each_workspace_gets_its_own_layout_back() {
        let paint = Workspace::new("paint", "Painting", Icon::Texture);
        let paint = paint.panel("a", Place::Center).panel("b", Place::Left);
        let scene = Workspace::new("scene", "Scene", Icon::Scene).panel("a", Place::Center);
        let mut workspaces = Workspaces::default();
        for workspace in [&paint, &scene] {
            workspaces.layout(workspace).add_missing(&workspace.panels);
        }
        workspaces.layout(&paint).close("a");

        let saved = serde_json::to_string(&workspaces).unwrap();
        let opened: Workspaces = serde_json::from_str(&saved).unwrap();
        let mut opened = opened.repaired();
        let layout = opened.layout(&paint);
        layout.add_missing(&paint.panels);
        assert!(!layout.is_open("a") && layout.is_open("b"));
        let layout = opened.layout(&scene);
        assert!(layout.is_open("a") && !layout.is_open("b"));
    }
}
