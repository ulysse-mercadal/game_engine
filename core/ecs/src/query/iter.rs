use super::data::QueryData;
use crate::entity::Entity;
use std::ops::Range;

/// Iterator over the entities matched by a query.
pub struct QueryIter<'q, D: QueryData> {
    cursor: D::Cursor,
    candidates: &'q [Entity],
    rows: Range<usize>,
}

impl<D: QueryData> QueryIter<'_, D> {
    /// # Safety
    /// The guard behind `cursor` must be held for `'q`, `rows` must be within
    /// its candidates, and no other live iterator or item may alias these rows
    /// unless `D` is read-only.
    pub(super) unsafe fn new(cursor: D::Cursor, rows: Range<usize>) -> Self {
        // SAFETY: guaranteed by the caller.
        let candidates = unsafe { D::candidates(&cursor) }.unwrap_or_default();
        Self {
            cursor,
            candidates,
            rows,
        }
    }
}

impl<'q, D: QueryData> Iterator for QueryIter<'q, D> {
    type Item = D::Item<'q>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        for row in self.rows.by_ref() {
            let entity = self.candidates[row];
            // SAFETY: candidates are unique, so each entity is fetched once.
            // The rest is guaranteed by `new`.
            if let Some(item) = unsafe { D::fetch(&self.cursor, entity, row) } {
                return Some(item);
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.rows.len()))
    }

    /// Internal iteration, used by `for_each`. A local cursor lets the compiler
    /// keep the storage pointers in registers.
    #[inline]
    fn fold<B, F: FnMut(B, Self::Item) -> B>(self, init: B, mut fold: F) -> B {
        let cursor = self.cursor;
        let mut result = init;
        for row in self.rows {
            let entity = self.candidates[row];
            // SAFETY: see `next`.
            if let Some(item) = unsafe { D::fetch(&cursor, entity, row) } {
                result = fold(result, item);
            }
        }
        result
    }
}
