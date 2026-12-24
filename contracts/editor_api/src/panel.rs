use crate::{Commands, View, WorldView};
use egui::Ui;
use engine_api::ecs::{ComponentStats, Entity, SystemStats};
use std::time::Duration;

/// A part of the window, that the user can move and close.
///
/// It is created again when its plugin is reloaded. Never put a type of the plugin in
/// the memory of egui: it would outlive the plugin, and the next version could have
/// another one with the same name.
pub trait Panel: Send {
    fn title(&self) -> &str;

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
}

/// What the user is working on, shared by every panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    entity: Option<Entity>,
}

impl Selection {
    /// It is always alive when panels are drawn.
    pub fn entity(&self) -> Option<Entity> {
        self.entity
    }

    pub fn select(&mut self, entity: Entity) {
        self.entity = Some(entity);
    }

    pub fn clear(&mut self) {
        self.entity = None;
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.entity == Some(entity)
    }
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
