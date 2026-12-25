use crate::Editor;
use crate::dock::Layout;
use crate::dock::tabs::{MORE_SPACE, Tab, show_more, title_width, visible};
use crate::menus::Choice;
use editor_api::Workspace;
use editor_api::egui::{
    Align2, Color32, Id, Key, KeyboardShortcut, Modifiers, Rect, Role, Sense, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};
use editor_api::ui_kit::{Theme, line_text, semibold, size, tr, tr_with};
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

    /// Where the panels of a workspace are. It is empty the first time, until
    /// [`Layout::add_missing`] fills it.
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

    /// The id of the workspace that is some tabs further, back to the first one after
    /// the last one.
    ///
    /// # Arguments
    ///
    /// * `step` - How many tabs. Below 0, it goes back.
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

/// The tabs at the top of the window.
impl Editor {
    /// The tabs of the workspaces. Those that do not fit are in a menu.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `area` - Where they go.
    pub(crate) fn workspace_tabs(&mut self, ui: &mut Ui, area: Rect) {
        let known = self.panels.workspaces().to_vec();
        let current = self.workspace().id;
        let active = known.iter().position(|it| it.id == current);
        let active = active.unwrap_or_default();
        let tabs: Vec<_> = known.iter().map(|it| tab(it)).collect();
        let widths = tabs.iter().map(|tab| title_width(ui, &tab.title) + 24.0);
        let widths: Vec<_> = widths.map(f32::ceil).collect();
        let shown = visible(&widths, active, area.width());
        let mut left = area.left();
        let mut chosen = None;
        for index in shown.iter().copied() {
            let place = pos2(left, area.center().y - size::ROW / 2.0);
            let place = Rect::from_min_size(place, vec2(widths[index], size::ROW));
            if show_tab(ui, place, &known[index], &tabs[index], index == active) {
                chosen = Some(index);
            }
            left = place.right() + 2.0;
        }
        if shown.len() < tabs.len() {
            let place = pos2(left, area.center().y - size::ROW / 2.0);
            let place = Rect::from_min_size(place, vec2(MORE_SPACE, size::ROW));
            let hidden = tabs.iter().enumerate();
            let hidden: Vec<_> = hidden.filter(|(index, _)| !shown.contains(index)).collect();
            chosen = chosen.or(show_more(ui, place, &hidden));
        }
        if let Some(chosen) = chosen {
            self.choose_from_toolbar(ui.ctx(), Choice::Workspace(known[chosen].id));
        }
    }
}

/// What the tab of a workspace shows.
///
/// # Arguments
///
/// * `workspace` - The workspace.
fn tab(workspace: &Workspace) -> Tab {
    Tab {
        title: tr(workspace.label).to_owned(),
        icon: workspace.icon,
        errors: 0,
        warnings: 0,
        has_failed: false,
    }
}

/// Draws the tab of a workspace. Returns whether it was clicked.
///
/// Screen readers get a longer name, since a panel can have the same title as a
/// workspace.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `area` - Where it goes.
/// * `workspace` - The workspace.
/// * `tab` - What it shows.
/// * `is_active` - Whether the workspace is open.
fn show_tab(ui: &Ui, area: Rect, workspace: &Workspace, tab: &Tab, is_active: bool) -> bool {
    let theme = Theme::of(ui);
    let id = Id::unique(("workspace", workspace.id));
    let response = ui.interact(area, id, Sense::click());
    let name = tr_with("{name} workspace", &[("name", &tab.title)]);
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, is_active, &name));
    let (fill, ink) = match (is_active, response.hovered()) {
        (true, _) => (theme.button, theme.text),
        (false, true) => (theme.thin_line, theme.text),
        (false, false) => (Color32::TRANSPARENT, theme.secondary),
    };
    let radius = area.height() / 2.0;
    ui.painter().rect_filled(area, radius, fill);
    if response.has_focus() {
        let painter = ui.painter();
        painter.rect_stroke(area, radius, theme.focus(), StrokeKind::Inside);
    }
    let align = Align2::CENTER_CENTER;
    line_text(ui, area, &tab.title, semibold(12.0), ink, align);
    response.clicked()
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
