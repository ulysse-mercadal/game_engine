use crate::panels::Panels;
use editor_api::Place;
use editor_api::egui::{Frame, Id, Ui, WidgetText};
use egui_tiles::{
    Behavior, Container, Linear, LinearDir, SimplificationOptions, Tile, TileId, Tiles, Tree,
    UiResponse,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Where the panels are in the window, by id. It is saved when the editor closes.
#[derive(Clone, Serialize, Deserialize)]
pub struct Layout {
    /// May hold panels of plugins that are not there for now.
    tree: Tree<String>,
    /// Panels that the user closed.
    closed: BTreeSet<String>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            tree: Tree::empty(Id::unique("panels")),
            closed: BTreeSet::new(),
        }
    }
}

impl Layout {
    /// Adds the panels that have no place yet.
    pub fn add_missing(&mut self, panels: &Panels) {
        // The center comes first: others go around it.
        for place in [Place::Center, Place::Bottom, Place::Left, Place::Right] {
            for panel in panels.iter().filter(|panel| panel.place == place) {
                if !self.is_open(panel.id) && !self.closed.contains(panel.id) {
                    self.add(panel.id, place, panels);
                }
            }
        }
    }

    pub fn is_open(&self, panel: &str) -> bool {
        self.tree.tiles.find_pane(&panel.to_owned()).is_some()
    }

    pub fn open(&mut self, panel: &str) {
        self.closed.remove(panel);
    }

    pub fn close(&mut self, panel: &str) {
        if let Some(tile) = self.tree.tiles.find_pane(&panel.to_owned()) {
            self.tree.remove_recursively(tile);
        }
        self.closed.insert(panel.to_owned());
    }

    /// Draws each visible panel with `draw`, which gets its id.
    pub fn ui(&mut self, ui: &mut Ui, titles: &dyn Fn(&str) -> String, draw: Draw) {
        let mut tabs = PanelTabs {
            titles,
            draw,
            closed: &mut self.closed,
        };
        self.tree.ui(&mut tabs, ui);
    }

    /// Puts a panel with those of the same place, or on a side of the window.
    fn add(&mut self, id: &str, place: Place, panels: &Panels) {
        let tile = self.tree.tiles.insert_pane(id.to_owned());
        let mut neighbors = panels.iter().filter(|panel| panel.place == place);
        let tabs = neighbors.find_map(|panel| self.tabs_of(panel.id));
        if let Some(Tile::Container(Container::Tabs(tabs))) =
            tabs.and_then(|tabs| self.tree.tiles.get_mut(tabs))
        {
            tabs.children.push(tile);
            return;
        }
        let tile = self.tree.tiles.insert_tab_tile(vec![tile]);
        self.tree.root = Some(match self.tree.root {
            Some(root) => self.split(root, tile, place),
            None => tile,
        });
    }

    fn tabs_of(&self, panel: &str) -> Option<TileId> {
        let tiles = &self.tree.tiles;
        let tabs = tiles.parent_of(tiles.find_pane(&panel.to_owned())?)?;
        matches!(tiles.get_container(tabs)?, Container::Tabs(_)).then_some(tabs)
    }

    fn split(&mut self, root: TileId, tile: TileId, place: Place) -> TileId {
        let (direction, children, first) = match place {
            Place::Left => (LinearDir::Horizontal, [tile, root], 0.2),
            Place::Right => (LinearDir::Horizontal, [root, tile], 0.75),
            Place::Bottom => (LinearDir::Vertical, [root, tile], 0.75),
            Place::Center => (LinearDir::Horizontal, [root, tile], 0.5),
        };
        let split = Linear::new_binary(direction, children, first);
        self.tree.tiles.insert_container(split)
    }
}

type Draw<'a> = &'a mut dyn FnMut(&str, &mut Ui);

struct PanelTabs<'a> {
    titles: &'a dyn Fn(&str) -> String,
    draw: Draw<'a>,
    closed: &'a mut BTreeSet<String>,
}

impl Behavior<String> for PanelTabs<'_> {
    fn pane_ui(&mut self, ui: &mut Ui, _: TileId, panel: &mut String) -> UiResponse {
        let margin = Frame::new().inner_margin(4);
        margin.show(ui, |ui| (self.draw)(panel, ui));
        UiResponse::None
    }

    fn tab_title_for_pane(&mut self, panel: &String) -> WidgetText {
        (self.titles)(panel).into()
    }

    fn is_tab_closable(&self, tiles: &Tiles<String>, tile: TileId) -> bool {
        tiles.get_pane(&tile).is_some()
    }

    fn on_tab_close(&mut self, tiles: &mut Tiles<String>, tile: TileId) -> bool {
        self.closed.extend(tiles.get_pane(&tile).cloned());
        true
    }

    fn simplification_options(&self) -> SimplificationOptions {
        SimplificationOptions {
            all_panes_must_have_tabs: true,
            ..SimplificationOptions::default()
        }
    }
}
