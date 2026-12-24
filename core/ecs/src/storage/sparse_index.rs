const PAGE_SIZE: usize = 4096;
const EMPTY: u32 = u32::MAX;

type Page = Option<Box<[u32; PAGE_SIZE]>>;

/// Maps an entity index to a row, with memory allocated page by page.
#[derive(Default)]
pub struct SparseIndex {
    pages: Vec<Page>,
}

impl SparseIndex {
    #[inline]
    pub fn get(&self, entity_index: u32) -> Option<usize> {
        let (page, offset) = locate(entity_index);
        let row = self.pages.get(page)?.as_ref()?[offset];
        (row != EMPTY).then_some(row as usize)
    }

    pub fn set(&mut self, entity_index: u32, row: usize) {
        let (page, offset) = locate(entity_index);
        if page >= self.pages.len() {
            self.pages.resize_with(page + 1, || None);
        }
        let page = self.pages[page].get_or_insert_with(|| Box::new([EMPTY; PAGE_SIZE]));
        page[offset] = row as u32;
    }

    pub fn clear(&mut self, entity_index: u32) {
        let (page, offset) = locate(entity_index);
        if let Some(Some(page)) = self.pages.get_mut(page) {
            page[offset] = EMPTY;
        }
    }

    pub fn memory_bytes(&self) -> usize {
        let allocated = self.pages.iter().flatten().count();
        self.pages.capacity() * size_of::<Page>() + allocated * PAGE_SIZE * size_of::<u32>()
    }
}

#[inline]
fn locate(entity_index: u32) -> (usize, usize) {
    let index = entity_index as usize;
    (index / PAGE_SIZE, index % PAGE_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_index_allocates_a_single_page() {
        let mut index = SparseIndex::default();
        index.set(1_000_000, 7);

        assert_eq!(index.get(1_000_000), Some(7));
        assert_eq!(index.get(999_999), None);
        assert_eq!(index.pages.iter().flatten().count(), 1);
    }

    #[test]
    fn cleared_entry_is_empty() {
        let mut index = SparseIndex::default();
        index.set(3, 0);
        index.clear(3);
        index.clear(50_000);
        assert_eq!(index.get(3), None);
    }
}
