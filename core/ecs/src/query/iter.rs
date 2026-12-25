use super::data::QueryData;
use crate::entity::Entity;
use std::ops::Range;

/// Iterator over the entities matched by a query.
pub struct QueryIter<'q, D: QueryData> {
    cursor: D::Cursor,
    candidates: &'q [Entity],
    rows: Range<usize>,
    /// Rows below this one need no lookup.
    aligned: usize,
}

impl<'q, D: QueryData> QueryIter<'q, D> {
    /// Visits every candidate.
    ///
    /// # Safety
    /// The guard behind `cursor` must be held for `'q`, and no other live iterator
    /// or item may alias these candidates unless `D` is read-only. Candidates must
    /// be unique, and the first `aligned` ones must be the aligned rows of the
    /// layout.
    ///
    /// # Arguments
    ///
    /// * `cursor` - Where the storages are.
    /// * `candidates` - The entities to look at.
    /// * `aligned` - How many of the first ones need no lookup.
    pub(super) unsafe fn new(cursor: D::Cursor, candidates: &'q [Entity], aligned: usize) -> Self {
        // SAFETY: guaranteed by the caller.
        unsafe { Self::with_rows(cursor, candidates, aligned, 0..candidates.len()) }
    }

    /// Only visits some of the candidates.
    ///
    /// # Safety
    /// See `new`, but only these rows must not be aliased.
    ///
    /// # Arguments
    ///
    /// * `cursor` - Where the storages are.
    /// * `candidates` - The entities to look at.
    /// * `aligned` - How many of the first ones need no lookup.
    /// * `rows` - Rows of the candidates to visit.
    pub(super) unsafe fn with_rows(
        cursor: D::Cursor,
        candidates: &'q [Entity],
        aligned: usize,
        rows: Range<usize>,
    ) -> Self {
        Self {
            cursor,
            candidates,
            rows,
            aligned,
        }
    }
}

impl<'q, D: QueryData> Iterator for QueryIter<'q, D> {
    type Item = D::Item<'q>;

    /// Always inlined. Left to itself, the compiler calls it for each entity, which is much slower.
    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        for row in self.rows.by_ref() {
            let entity = self.candidates[row];
            // SAFETY: candidates are unique, so each entity is fetched once.
            // The rest is guaranteed by `new`.
            let item = unsafe {
                if row < self.aligned {
                    D::fetch_aligned(&self.cursor, entity, row)
                } else {
                    D::fetch(&self.cursor, entity, row)
                }
            };
            if item.is_some() {
                return item;
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.rows.len()))
    }

    /// Internal iteration, used by `for_each`. A local cursor lets the compiler
    /// keep the storage pointers in registers, and each kind of row has its own loop.
    #[inline]
    fn fold<B, F: FnMut(B, Self::Item) -> B>(self, init: B, mut fold: F) -> B {
        let cursor = self.cursor;
        let middle = self.aligned.clamp(self.rows.start, self.rows.end);
        let mut result = init;
        for row in self.rows.start..middle {
            let entity = self.candidates[row];
            // SAFETY: see `next`.
            if let Some(item) = unsafe { D::fetch_aligned(&cursor, entity, row) } {
                result = fold(result, item);
            }
        }
        for row in middle..self.rows.end {
            let entity = self.candidates[row];
            // SAFETY: see `next`.
            if let Some(item) = unsafe { D::fetch(&cursor, entity, row) } {
                result = fold(result, item);
            }
        }
        result
    }
}
