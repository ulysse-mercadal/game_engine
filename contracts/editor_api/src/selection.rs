use engine_api::ecs::Entity;
use std::collections::HashSet;

/// What the user is working on, shared by every panel.
///
/// A change is only visible at the next frame, so that every panel of a frame shows the
/// same entities, and can finish what the user was doing with them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The main one is the last.
    entities: Vec<Entity>,
    /// The same, to find them fast.
    known: HashSet<Entity>,
    /// What panels selected during this frame.
    next: Option<Vec<Entity>>,
    hovered: Option<Entity>,
    /// What is under the mouse during this frame.
    next_hovered: Option<Entity>,
}

impl Selection {
    /// Every selected entity, in the order in which they were. They are always alive when
    /// panels are drawn.
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    /// The last one, for what can only show one entity.
    pub fn main(&self) -> Option<Entity> {
        self.entities.last().copied()
    }

    /// Whether an entity is selected.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn contains(&self, entity: Entity) -> bool {
        self.known.contains(&entity)
    }

    /// Selects this entity only.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn select(&mut self, entity: Entity) {
        self.select_all([entity]);
    }

    /// Selects these entities only. The last one becomes the main one.
    ///
    /// # Arguments
    ///
    /// * `entities` - The entities.
    pub fn select_all(&mut self, entities: impl IntoIterator<Item = Entity>) {
        self.next = Some(unique(entities));
    }

    /// Adds an entity to the others, or takes it away if it was there.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn toggle(&mut self, entity: Entity) {
        let next = self.next.get_or_insert_with(|| self.entities.clone());
        match next.iter().position(|known| *known == entity) {
            Some(index) => _ = next.remove(index),
            None => next.push(entity),
        }
    }

    /// Selects nothing.
    pub fn clear(&mut self) {
        self.next = Some(Vec::new());
    }

    /// Tells the other panels what is under the mouse, to call at each frame.
    ///
    /// # Arguments
    ///
    /// * `entity` - What is under the mouse.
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
    /// Shows what just changed right away: selects these entities, unless they already
    /// are, maybe among others. What a panel selected still comes after.
    ///
    /// # Arguments
    ///
    /// * `entities` - The entities.
    pub fn show(&mut self, entities: Vec<Entity>) {
        if !entities.iter().all(|entity| self.contains(*entity)) {
            self.set(unique(entities));
        }
    }

    /// Forgets the entities that are not there anymore, right away.
    ///
    /// # Arguments
    ///
    /// * `is_alive` - Whether an entity is still there.
    pub fn keep(&mut self, is_alive: impl Fn(Entity) -> bool) {
        self.entities.retain(|entity| is_alive(*entity));
        self.known.retain(|entity| is_alive(*entity));
        if let Some(next) = &mut self.next {
            next.retain(|entity| is_alive(*entity));
        }
    }

    /// Makes the last changes visible. Returns `false` if there was none.
    pub fn update(&mut self) -> bool {
        let next = self.next.take();
        let is_changed = next.is_some();
        if let Some(next) = next {
            self.set(next);
        }
        let hovered = self.next_hovered.take();
        let is_hover_new = hovered != self.hovered;
        self.hovered = hovered;
        is_changed || is_hover_new
    }

    /// Changes what is selected right away.
    ///
    /// # Arguments
    ///
    /// * `entities` - The entities, each only once.
    fn set(&mut self, entities: Vec<Entity>) {
        self.known = entities.iter().copied().collect();
        self.entities = entities;
    }
}

/// The same entities, each only once.
///
/// # Arguments
///
/// * `entities` - The entities.
fn unique(entities: impl IntoIterator<Item = Entity>) -> Vec<Entity> {
    let mut seen = HashSet::new();
    let entities = entities.into_iter();
    entities.filter(|entity| seen.insert(*entity)).collect()
}
