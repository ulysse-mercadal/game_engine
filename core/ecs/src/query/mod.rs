mod data;
mod iter;
mod layout;
mod terms;

pub use data::{Mut, QueryData, ReadOnlyQueryData};
pub use iter::QueryIter;
pub use terms::{Added, Changed, With, Without};

use crate::entity::Entity;
use crate::tick::Ticks;
use crate::world::World;
use rayon::prelude::*;
use std::ops::Range;
use std::ptr::NonNull;

/// Fewest rows given to a thread. Below that, splitting costs more than it saves.
const MIN_ROWS_PER_TASK: usize = 4096;

/// Borrow of every entity that matches `D`, such as `(&mut Position, &Velocity)`.
///
/// Storages are locked once, when the query is created. Nothing is locked while
/// iterating.
pub struct Query<'w, D: QueryData> {
    /// Declared before the guard so that it never outlives it.
    cursor: D::Cursor,
    /// Entities to look at. Owned by one of the storages under `_guard`.
    candidates: NonNull<[Entity]>,
    /// The first rows of `candidates`, which need no lookup.
    aligned: usize,
    _guard: D::Guard<'w>,
}

impl<'w, D: QueryData> Query<'w, D> {
    /// Borrows the storages, and finds the shortest list of entities to look at.
    ///
    /// # Arguments
    ///
    /// * `world` - The world to query.
    /// * `ticks` - Since when a value counts as changed.
    pub(crate) fn new(world: &'w World, ticks: Ticks) -> Self {
        const {
            assert!(
                D::SELECTS_ENTITIES,
                "a query needs at least one required component"
            );
        }
        let mut guard = D::borrow(world);
        let cursor = D::cursor(&mut guard, ticks);
        let layout = D::layout(&guard);
        // SAFETY: `guard` is held until the query is dropped.
        let shortest = unsafe { D::candidates(&cursor) }.unwrap_or_default();
        let members = layout.members();
        let candidates = members.filter(|members| members.len() <= shortest.len());
        Self {
            candidates: candidates.unwrap_or_else(|| NonNull::from(shortest)),
            aligned: layout.aligned_rows(),
            cursor,
            _guard: guard,
        }
    }

    /// Goes through the matches, to change them.
    pub fn iter_mut(&mut self) -> QueryIter<'_, D> {
        // SAFETY: `&mut self` makes this the only iterator, and the guard is
        // held for as long as `self` is borrowed.
        unsafe { QueryIter::new(self.cursor, self.candidates(), self.aligned) }
    }

    /// Values of one entity, to change them. `None` if it does not match.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity to look for.
    pub fn get_mut(&mut self, entity: Entity) -> Option<D::Item<'_>> {
        // SAFETY: `&mut self` makes this the only access, and the guard is held.
        unsafe { D::fetch(&self.cursor, entity, usize::MAX) }
    }

    /// Calls a function for each match, from several threads when there are enough.
    ///
    /// # Arguments
    ///
    /// * `run` - Receives each match.
    pub fn par_for_each(&mut self, run: impl Fn(D::Item<'_>) + Send + Sync)
    where
        D::Cursor: Send + Sync,
    {
        let candidates = self.candidates();
        let aligned = self.aligned;
        let tasks = candidates.len().div_ceil(MIN_ROWS_PER_TASK);
        if tasks <= 1 {
            return self.iter_mut().for_each(run);
        }
        let cursor = &self.cursor;
        (0..tasks).into_par_iter().for_each(|task| {
            // SAFETY: tasks cover disjoint rows, so no entity is visited twice,
            // and `&mut self` excludes any other access.
            let iter: QueryIter<'_, D> = unsafe {
                QueryIter::with_rows(
                    *cursor,
                    candidates,
                    aligned,
                    task_rows(task, candidates.len()),
                )
            };
            iter.for_each(&run);
        });
    }

    fn candidates(&self) -> &[Entity] {
        // SAFETY: the guard is held for as long as `self` is borrowed.
        unsafe { self.candidates.as_ref() }
    }
}

impl<D: ReadOnlyQueryData> Query<'_, D> {
    /// Goes through the matches.
    pub fn iter(&self) -> QueryIter<'_, D> {
        // SAFETY: a read-only query only hands out shared references, and the
        // guard is held for as long as `self` is borrowed.
        unsafe { QueryIter::new(self.cursor, self.candidates(), self.aligned) }
    }

    /// Values of one entity. `None` if it does not match.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity to look for.
    pub fn get(&self, entity: Entity) -> Option<D::Item<'_>> {
        // SAFETY: see `iter`.
        unsafe { D::fetch(&self.cursor, entity, usize::MAX) }
    }
}

impl<'q, D: QueryData> IntoIterator for &'q mut Query<'_, D> {
    type Item = D::Item<'q>;
    type IntoIter = QueryIter<'q, D>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<'q, D: ReadOnlyQueryData> IntoIterator for &'q Query<'_, D> {
    type Item = D::Item<'q>;
    type IntoIter = QueryIter<'q, D>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Rows that a task visits.
///
/// # Arguments
///
/// * `task` - Number of the task.
/// * `candidates` - How many entities there are to look at.
fn task_rows(task: usize, candidates: usize) -> Range<usize> {
    let start = task * MIN_ROWS_PER_TASK;
    start..(start + MIN_ROWS_PER_TASK).min(candidates)
}
