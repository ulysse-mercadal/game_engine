mod data;
mod iter;
mod terms;

pub use data::{Mut, QueryData, ReadOnlyQueryData};
pub use iter::QueryIter;
pub use terms::{Added, Changed, With, Without};

use crate::entity::Entity;
use crate::tick::Ticks;
use crate::world::World;
use rayon::prelude::*;
use std::ops::Range;

/// Fewest rows given to a thread. Below that, splitting costs more than it saves.
const MIN_ROWS_PER_TASK: usize = 4096;

/// Borrow of every entity that matches `D`, such as `(&mut Position, &Velocity)`.
///
/// Storages are locked once, when the query is created. Nothing is locked while
/// iterating.
pub struct Query<'w, D: QueryData> {
    // Declared before the guard so that it never outlives it.
    cursor: D::Cursor,
    candidates: usize,
    _guard: D::Guard<'w>,
}

impl<'w, D: QueryData> Query<'w, D> {
    pub(crate) fn new(world: &'w World, ticks: Ticks) -> Self {
        const {
            assert!(
                D::SELECTS_ENTITIES,
                "a query needs at least one required component"
            );
        }
        let mut guard = D::borrow(world);
        let cursor = D::cursor(&mut guard, ticks);
        // SAFETY: `guard` is held until the query is dropped.
        let candidates = unsafe { D::candidates(&cursor) };
        Self {
            candidates: candidates.map_or(0, <[Entity]>::len),
            cursor,
            _guard: guard,
        }
    }

    pub fn iter_mut(&mut self) -> QueryIter<'_, D> {
        // SAFETY: `&mut self` makes this the only iterator, and the guard is
        // held for as long as `self` is borrowed.
        unsafe { QueryIter::new(self.cursor, self.rows()) }
    }

    pub fn get_mut(&mut self, entity: Entity) -> Option<D::Item<'_>> {
        // SAFETY: `&mut self` makes this the only access, and the guard is held.
        unsafe { D::fetch(&self.cursor, entity, usize::MAX) }
    }

    /// Calls `run` for each match, from several threads when there are enough.
    pub fn par_for_each(&mut self, run: impl Fn(D::Item<'_>) + Send + Sync)
    where
        D::Cursor: Send + Sync,
    {
        let candidates = self.candidates;
        let tasks = candidates.div_ceil(MIN_ROWS_PER_TASK);
        if tasks <= 1 {
            return self.iter_mut().for_each(run);
        }
        let cursor = &self.cursor;
        (0..tasks).into_par_iter().for_each(|task| {
            // SAFETY: tasks cover disjoint rows, so no entity is visited twice,
            // and `&mut self` excludes any other access.
            let iter: QueryIter<'_, D> =
                unsafe { QueryIter::new(*cursor, task_rows(task, candidates)) };
            iter.for_each(&run);
        });
    }

    fn rows(&self) -> Range<usize> {
        0..self.candidates
    }
}

impl<D: ReadOnlyQueryData> Query<'_, D> {
    pub fn iter(&self) -> QueryIter<'_, D> {
        // SAFETY: a read-only query only hands out shared references, and the
        // guard is held for as long as `self` is borrowed.
        unsafe { QueryIter::new(self.cursor, self.rows()) }
    }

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

fn task_rows(task: usize, candidates: usize) -> Range<usize> {
    let start = task * MIN_ROWS_PER_TASK;
    start..(start + MIN_ROWS_PER_TASK).min(candidates)
}
