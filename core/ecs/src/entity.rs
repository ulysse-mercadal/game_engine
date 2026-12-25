use crate::error::EcsError;
use bevy_reflect::{Reflect, ReflectDeserialize, ReflectSerialize};
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicI64, Ordering};

/// Handle to an entity.
///
/// Indices are reused after a despawn, generations are not, so a stale handle
/// never reaches the entity that took its place.
#[derive(Clone, Copy, Eq, PartialOrd, Ord, Reflect)]
#[repr(C, align(8))]
#[reflect(opaque, Serialize, Deserialize, PartialEq, Hash, Debug)]
pub struct Entity {
    index: u32,
    generation: u32,
}

/// A handle to nothing, that no entity ever has.
impl Default for Entity {
    fn default() -> Self {
        Self::new(u32::MAX, u32::MAX)
    }
}

impl Entity {
    /// Limits what a corrupt scene file can make the engine allocate.
    pub const MAX_INDEX: u32 = (1 << 24) - 1;

    /// Makes a handle from its two parts. The entity may not exist.
    ///
    /// # Arguments
    ///
    /// * `index` - Place of the entity.
    /// * `generation` - Tells it apart from the other entities that had the same index.
    pub const fn new(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    /// Place of the entity, which another one can take after it.
    pub const fn index(self) -> u32 {
        self.index
    }

    /// What tells apart the entities that had the same index.
    pub const fn generation(self) -> u32 {
        self.generation
    }

    #[inline]
    const fn to_bits(self) -> u64 {
        (self.generation as u64) << u32::BITS | self.index as u64
    }
}

/// Compares both fields at once, as queries do it for each row.
impl PartialEq for Entity {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

impl Hash for Entity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.to_bits().hash(state);
    }
}

impl fmt::Debug for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}v{}", self.index, self.generation)
    }
}

/// Saved as a text such as `4v1`, since a part of a handle means nothing.
impl Serialize for Entity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&format_args!("{self:?}"))
    }
}

impl<'de> Deserialize<'de> for Entity {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let parts = text.split_once('v').and_then(|(index, generation)| {
            Some(Self::new(index.parse().ok()?, generation.parse().ok()?))
        });
        parts.ok_or_else(|| D::Error::custom(format!("`{text}` is not an entity")))
    }
}

#[derive(Clone, Copy, Default)]
struct Slot {
    /// Generation of the entity living here, or of the last one that did.
    generation: u32,
    /// Generation given to the next entity spawned here.
    next: u32,
    /// Position in the free list, when there.
    free_position: u32,
    alive: bool,
    /// See [`Entities::keep`].
    kept: bool,
}

impl Slot {
    fn occupy(&mut self) -> u32 {
        self.generation = self.next;
        self.next += 1;
        self.alive = true;
        self.generation
    }

    fn is_exhausted(&self) -> bool {
        self.next == u32::MAX
    }
}

/// Allocates entity handles.
///
/// Systems running in parallel reserve handles through a shared reference.
/// Reserved entities come to life at the next [`Entities::flush`].
#[derive(Default)]
pub(crate) struct Entities {
    slots: Vec<Slot>,
    free: Vec<u32>,
    /// Number of free indices left to reserve. Once negative, its opposite is
    /// the number of reserved indices past the end of `slots`.
    available: AtomicI64,
    alive: usize,
}

impl Entities {
    /// Creates an entity.
    pub fn spawn(&mut self) -> Entity {
        let entity = self.reserve();
        self.flush();
        entity
    }

    /// Gives the handle of an entity that is alive after the next [`Entities::flush`].
    /// Several threads can call it at once.
    pub fn reserve(&self) -> Entity {
        let available = self.available.fetch_sub(1, Ordering::Relaxed);
        if available > 0 {
            let index = self.free[available as usize - 1];
            return Entity::new(index, self.slots[index as usize].next);
        }
        let index = self.slots.len() as i64 - available;
        Entity::new(checked_index(index), 0)
    }

    /// Brings every reserved entity to life.
    pub fn flush(&mut self) {
        let available = *self.available.get_mut();
        let still_free = available.max(0) as usize;
        for index in self.free.drain(still_free..) {
            self.slots[index as usize].occupy();
            self.alive += 1;
        }
        for _ in available..0 {
            let mut slot = Slot::default();
            slot.occupy();
            self.slots.push(slot);
            self.alive += 1;
        }
        self.sync_available();
    }

    /// Respawns an entity under the exact handle it had before.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    ///
    /// # Errors
    ///
    /// Fails if the handle is not valid, or if its index is in use.
    pub fn restore(&mut self, entity: Entity) -> Result<(), EcsError> {
        if entity.index > Entity::MAX_INDEX || entity.generation == u32::MAX {
            return Err(EcsError::InvalidEntity(entity));
        }
        self.flush();
        self.grow_to(entity.index);
        let index = entity.index as usize;
        if self.slots[index].alive {
            return Err(EcsError::IndexInUse(entity));
        }
        self.take_free(entity.index);

        let slot = &mut self.slots[index];
        slot.generation = entity.generation;
        slot.next = slot.next.max(entity.generation + 1);
        slot.alive = true;
        self.alive += 1;
        self.sync_available();
        Ok(())
    }

    /// Kills an entity, and returns whether it was alive.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        self.flush();
        if !self.is_alive(entity) {
            return false;
        }
        let slot = &mut self.slots[entity.index as usize];
        slot.alive = false;
        self.alive -= 1;
        if !slot.is_exhausted() && !slot.kept {
            self.push_free(entity.index);
        }
        self.sync_available();
        true
    }

    /// Never gives the index of an entity to another one, so that it can always be
    /// restored. Does nothing if it is dead.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn keep(&mut self, entity: Entity) {
        self.flush();
        if self.is_alive(entity) {
            self.slots[entity.index as usize].kept = true;
        }
    }

    /// Whether this very entity is alive, and not another one with the same index.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    pub fn is_alive(&self, entity: Entity) -> bool {
        self.slots
            .get(entity.index as usize)
            .is_some_and(|slot| slot.alive && slot.generation == entity.generation)
    }

    /// Number of entities that are alive.
    pub fn len(&self) -> usize {
        self.alive
    }

    /// Every entity that is alive, by index.
    pub fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.alive)
            .map(|(index, slot)| Entity::new(index as u32, slot.generation))
    }

    /// Makes room for an index.
    ///
    /// # Arguments
    ///
    /// * `index` - The index that must exist.
    fn grow_to(&mut self, index: u32) {
        for new_index in self.slots.len() as u32..=index {
            self.slots.push(Slot::default());
            self.push_free(new_index);
        }
    }

    /// Makes an index available.
    ///
    /// # Arguments
    ///
    /// * `index` - The index, which nobody uses.
    fn push_free(&mut self, index: u32) {
        self.slots[index as usize].free_position = self.free.len() as u32;
        self.free.push(index);
    }

    /// Takes an index out of the free list, unless it is not there: its generations ran
    /// out, or it is kept.
    ///
    /// # Arguments
    ///
    /// * `index` - The index.
    fn take_free(&mut self, index: u32) {
        let position = self.slots[index as usize].free_position as usize;
        if self.free.get(position) != Some(&index) {
            return;
        }
        self.free.swap_remove(position);
        if let Some(moved) = self.free.get(position) {
            self.slots[*moved as usize].free_position = position as u32;
        }
    }

    fn sync_available(&mut self) {
        *self.available.get_mut() = self.free.len() as i64;
    }
}

/// Checks that an index is within the limit.
///
/// # Arguments
///
/// * `index` - The index.
///
/// # Panics
///
/// Panics over [`Entity::MAX_INDEX`].
fn checked_index(index: i64) -> u32 {
    u32::try_from(index)
        .ok()
        .filter(|index| *index <= Entity::MAX_INDEX)
        .expect("too many entities")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_is_saved_as_text() {
        let entity = Entity::new(4, 1);
        let saved = serde_json::to_string(&entity).unwrap();
        assert_eq!(saved, "\"4v1\"");
        assert_eq!(serde_json::from_str::<Entity>(&saved).unwrap(), entity);
        assert!(serde_json::from_str::<Entity>("\"4\"").is_err());
    }

    #[test]
    fn stale_handle_is_dead_after_reuse() {
        let mut entities = Entities::default();
        let first = entities.spawn();
        assert!(entities.despawn(first));
        let second = entities.spawn();

        assert_eq!(first.index(), second.index());
        assert!(!entities.is_alive(first));
        assert!(!entities.despawn(first));
        assert!(entities.is_alive(second));
    }

    #[test]
    fn reserved_entities_live_after_flush() {
        let mut entities = Entities::default();
        let recycled = entities.spawn();
        entities.despawn(recycled);

        let reserved: Vec<_> = (0..3).map(|_| entities.reserve()).collect();
        assert!(reserved.iter().all(|entity| !entities.is_alive(*entity)));

        entities.flush();
        assert!(reserved.iter().all(|entity| entities.is_alive(*entity)));
        assert_eq!(entities.len(), 3);
        assert_eq!(entities.spawn().index(), 3);
    }

    #[test]
    fn restored_index_is_never_handed_out_twice() {
        let mut entities = Entities::default();
        let restored = Entity::new(2, 5);
        assert_eq!(entities.restore(restored), Ok(()));
        assert_eq!(
            entities.restore(restored),
            Err(EcsError::IndexInUse(restored))
        );

        let others: Vec<_> = (0..3).map(|_| entities.spawn()).collect();
        assert!(others.iter().all(|entity| entity.index() != 2));
        assert!(entities.is_alive(restored));
    }

    #[test]
    fn a_kept_index_only_goes_back_to_its_entity() {
        let mut entities = Entities::default();
        let kept = entities.spawn();
        entities.keep(kept);
        for _ in 0..2 {
            entities.despawn(kept);
            assert_ne!(entities.spawn().index(), kept.index());
            assert_eq!(entities.restore(kept), Ok(()));
        }
    }

    #[test]
    fn restoring_an_old_generation_does_not_replay_newer_ones() {
        let mut entities = Entities::default();
        let first = entities.spawn();
        entities.despawn(first);
        let second = entities.spawn();
        entities.despawn(second);

        assert_eq!(entities.restore(first), Ok(()));
        entities.despawn(first);
        assert!(entities.spawn().generation() > second.generation());
    }

    #[test]
    fn free_list_stays_consistent_after_restores() {
        let mut entities = Entities::default();
        let spawned: Vec<_> = (0..6).map(|_| entities.spawn()).collect();
        for entity in &spawned {
            entities.despawn(*entity);
        }
        for index in [1, 4, 0] {
            assert_eq!(entities.restore(spawned[index]), Ok(()));
        }
        let mut indices: Vec<_> = (0..4).map(|_| entities.spawn().index()).collect();
        indices.sort_unstable();
        assert_eq!(indices, [2, 3, 5, 6]);
    }

    #[test]
    fn corrupt_handles_are_refused() {
        let mut entities = Entities::default();
        for entity in [Entity::new(u32::MAX - 1, 0), Entity::new(0, u32::MAX)] {
            let error = entities.restore(entity);
            assert_eq!(error, Err(EcsError::InvalidEntity(entity)));
        }
        assert!(entities.slots.is_empty());
    }

    #[test]
    fn index_is_retired_once_generations_run_out() {
        let mut entities = Entities::default();
        let last = Entity::new(0, u32::MAX - 1);
        assert_eq!(entities.restore(last), Ok(()));
        entities.despawn(last);
        assert_eq!(entities.spawn(), Entity::new(1, 0));
    }
}
