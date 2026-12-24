use super::data::QueryData;
use crate::entity::Entity;
use std::ops::Range;

/// Iterator over the entities matched by a query.
pub struct QueryIter<'q, D: QueryData> {
    cursor: D::Cursor,
    candidates: &'q [Entity],
    /// Rows that need no lookup, visited first.
    aligned: Range<usize>,
    others: Range<usize>,
}

impl<'q, D: QueryData> QueryIter<'q, D> {
    /// # Safety
    /// The guard behind `cursor` must be held for `'q`, and no other live iterator
    /// or item may alias these candidates unless `D` is read-only. Candidates must
    /// be unique, and the first `aligned` ones must be the aligned rows of the
    /// layout.
    pub(super) unsafe fn new(cursor: D::Cursor, candidates: &'q [Entity], aligned: usize) -> Self {
        // SAFETY: guaranteed by the caller.
        unsafe { Self::with_rows(cursor, candidates, aligned, 0..candidates.len()) }
    }

    /// Only visits `rows`.
    ///
    /// # Safety
    /// See `new`, but only these rows must not be aliased.
    pub(super) unsafe fn with_rows(
        cursor: D::Cursor,
        candidates: &'q [Entity],
        aligned: usize,
        rows: Range<usize>,
    ) -> Self {
        let middle = aligned.clamp(rows.start, rows.end);
        Self {
            cursor,
            candidates,
            aligned: rows.start..middle,
            others: middle..rows.end,
        }
    }
}

impl<'q, D: QueryData> Iterator for QueryIter<'q, D> {
    type Item = D::Item<'q>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        for row in self.aligned.by_ref() {
            let entity = self.candidates[row];
            // SAFETY: candidates are unique, so each entity is fetched once.
            // The rest is guaranteed by `new`.
            if let Some(item) = unsafe { D::fetch_aligned(&self.cursor, entity, row) } {
                return Some(item);
            }
        }
        for row in self.others.by_ref() {
            let entity = self.candidates[row];
            // SAFETY: see above.
            if let Some(item) = unsafe { D::fetch(&self.cursor, entity, row) } {
                return Some(item);
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.aligned.len() + self.others.len()))
    }

    /// Internal iteration, used by `for_each`. A local cursor lets the compiler
    /// keep the storage pointers in registers.
    #[inline]
    fn fold<B, F: FnMut(B, Self::Item) -> B>(self, init: B, mut fold: F) -> B {
        let cursor = self.cursor;
        let mut result = init;
        for row in self.aligned {
            let entity = self.candidates[row];
            // SAFETY: see `next`.
            if let Some(item) = unsafe { D::fetch_aligned(&cursor, entity, row) } {
                result = fold(result, item);
            }
        }
        for row in self.others {
            let entity = self.candidates[row];
            // SAFETY: see `next`.
            if let Some(item) = unsafe { D::fetch(&cursor, entity, row) } {
                result = fold(result, item);
            }
        }
        result
    }
}
