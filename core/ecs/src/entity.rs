use bevy_reflect::{Reflect, ReflectDeserialize, ReflectSerialize};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicI64, Ordering};

/// Handle to an entity.
///
/// Indices are reused after a despawn, generations are not, so a stale handle
/// never reaches the entity that took its place.
#[derive(Clone, Copy, Eq, PartialOrd, Ord, Serialize, Deserialize, Reflect)]
#[repr(C, align(8))]
#[reflect(opaque, Serialize, Deserialize, PartialEq, Hash, Debug)]
pub struct Entity {
    index: u32,
    generation: u32,
}

impl Entity {
    pub const fn new(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    pub const fn index(self) -> u32 {
        self.index
    }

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

#[derive(Clone, Copy, Default)]
struct Slot {
    /// Generation of the entity living here, or of the last one that did.
    generation: u32,
    /// Generation given to the next entity spawned here.
    next: u32,
    alive: bool,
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
    pub fn spawn(&mut self) -> Entity {
        let entity = self.reserve();
        self.flush();
        entity
    }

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
    pub fn restore(&mut self, entity: Entity) -> bool {
        self.flush();
        let index = entity.index as usize;
        if entity.generation == u32::MAX || self.slots.get(index).is_some_and(|slot| slot.alive) {
            return false;
        }
        self.grow_to(entity.index);
        self.free.retain(|free| *free != entity.index);

        let slot = &mut self.slots[index];
        slot.generation = entity.generation;
        slot.next = slot.next.max(entity.generation + 1);
        slot.alive = true;
        self.alive += 1;
        self.sync_available();
        true
    }

    pub fn despawn(&mut self, entity: Entity) -> bool {
        self.flush();
        if !self.is_alive(entity) {
            return false;
        }
        let slot = &mut self.slots[entity.index as usize];
        slot.alive = false;
        self.alive -= 1;
        if !slot.is_exhausted() {
            self.free.push(entity.index);
        }
        self.sync_available();
        true
    }

    pub fn is_alive(&self, entity: Entity) -> bool {
        self.slots
            .get(entity.index as usize)
            .is_some_and(|slot| slot.alive && slot.generation == entity.generation)
    }

    pub fn len(&self) -> usize {
        self.alive
    }

    pub fn iter(&self) -> impl Iterator<Item = Entity> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.alive)
            .map(|(index, slot)| Entity::new(index as u32, slot.generation))
    }

    fn grow_to(&mut self, index: u32) {
        for new_index in self.slots.len() as u32..=index {
            self.slots.push(Slot::default());
            self.free.push(new_index);
        }
    }

    fn sync_available(&mut self) {
        *self.available.get_mut() = self.free.len() as i64;
    }
}

/// `u32::MAX` is kept as the null value of the sparse index.
fn checked_index(index: i64) -> u32 {
    u32::try_from(index)
        .ok()
        .filter(|index| *index != u32::MAX)
        .expect("too many entities")
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(entities.restore(restored));
        assert!(!entities.restore(restored));

        let others: Vec<_> = (0..3).map(|_| entities.spawn()).collect();
        assert!(others.iter().all(|entity| entity.index() != 2));
        assert!(entities.is_alive(restored));
    }

    #[test]
    fn restoring_an_old_generation_does_not_replay_newer_ones() {
        let mut entities = Entities::default();
        let first = entities.spawn();
        entities.despawn(first);
        let second = entities.spawn();
        entities.despawn(second);

        assert!(entities.restore(first));
        entities.despawn(first);
        assert!(entities.spawn().generation() > second.generation());
    }
}
