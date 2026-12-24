use crate::{Commands, Looks, Messages, View, WorldView};
use egui::Ui;
use engine_api::ecs::{ComponentStats, Entity, SystemStats};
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
    /// Name of the scene.
    pub scene: &'a str,
}

/// What the user is working on, shared by every panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    entity: Option<Entity>,
    /// What a panel selected during this frame.
    next: Option<Option<Entity>>,
    hovered: Option<Entity>,
    /// What is under the mouse during this frame.
    next_hovered: Option<Entity>,
}

/// A change is only visible at the next frame, so that every panel of a frame shows the
/// same entity, and can finish what the user was doing with it.
impl Selection {
    /// It is always alive when panels are drawn.
    pub fn entity(&self) -> Option<Entity> {
        self.entity
    }

    pub fn select(&mut self, entity: Entity) {
        self.next = Some(Some(entity));
    }

    pub fn clear(&mut self) {
        self.next = Some(None);
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.entity == Some(entity)
    }

    /// Tells the other panels what is under the mouse, to call at each frame.
    pub fn hover(&mut self, entity: Entity) {
        self.next_hovered = Some(entity);
    }

    /// What was under the mouse in the last frame. It may have been removed since.
    pub fn hovered(&self) -> Option<Entity> {
        self.hovered
    }
}

/// For the editor.
impl Selection {
    /// Selects an entity right away. What a panel selected still comes after.
    pub fn show(&mut self, entity: Entity) {
        self.entity = Some(entity);
    }

    /// Makes the last changes visible. Returns `false` if there was none.
    pub fn update(&mut self) -> bool {
        let next = self.next.take();
        self.entity = next.unwrap_or(self.entity);
        let hovered = self.next_hovered.take();
        let is_hover_new = hovered != self.hovered;
        self.hovered = hovered;
        next.is_some() || is_hover_new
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
