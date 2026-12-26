use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// How many values are in a page.
const PAGE: usize = 4096;

/// A value for each vertex or triangle of a mesh that is drawn, for the passes that show it. A copy costs little: it
/// shares all that is not changed later.
#[derive(Clone, Debug)]
pub struct DrawnValues<T> {
    /// The name of the mesh.
    pub name: String,
    pages: Vec<Arc<Page<T>>>,
    edits: u64,
}

/// Values that follow each other.
#[derive(Clone, Debug)]
struct Page<T> {
    values: Vec<T>,
    /// See [`DrawnValues::edits`].
    edits: u64,
}

impl<T: Copy> DrawnValues<T> {
    /// How many values follow each other in what [`changed_since`](Self::changed_since) gives, but for the last ones.
    pub const PAGE: usize = PAGE;

    /// The values of a mesh that is drawn.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the mesh.
    /// * `values` - All of them, in the order that they are drawn in.
    pub fn new(name: String, values: &[T]) -> Self {
        let edits = next_edit();
        let page = |values: &[T]| {
            let values = values.to_vec();
            Arc::new(Page { values, edits })
        };
        Self {
            name,
            pages: values.chunks(PAGE).map(page).collect(),
            edits,
        }
    }

    /// Adds values at the end.
    ///
    /// # Arguments
    ///
    /// * `values` - The new ones.
    pub fn extend(&mut self, values: &[T]) {
        let last = self.pages.pop();
        let mut all = last.map_or_else(Vec::new, |page| page.values.clone());
        all.extend(values);
        self.edits = next_edit();
        let edits = self.edits;
        let page = |values: &[T]| {
            let values = values.to_vec();
            Arc::new(Page { values, edits })
        };
        self.pages.extend(all.chunks(PAGE).map(page));
    }

    /// Changes some of the values.
    ///
    /// # Arguments
    ///
    /// * `changes` - The index of each one, with its new value. Those that are not there are left out.
    pub fn change(&mut self, changes: &[(u32, T)]) {
        self.edits = next_edit();
        for (index, new) in changes {
            let index = *index as usize;
            let page = self.pages.get_mut(index / PAGE).map(Arc::make_mut);
            let Some(page) = page.filter(|page| index % PAGE < page.values.len()) else {
                continue;
            };
            page.values[index % PAGE] = *new;
            page.edits = self.edits;
        }
    }

    /// The last change. It gets larger each time, and no other values ever have the same.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// How many there are.
    pub fn count(&self) -> usize {
        self.pages.iter().map(|page| page.values.len()).sum()
    }

    /// What changed after an [edit](Self::edits): the index of a first one, with the values from there. 0 gives all of
    /// them.
    ///
    /// # Arguments
    ///
    /// * `edits` - The last change that is already known.
    pub fn changed_since(&self, edits: u64) -> impl Iterator<Item = (usize, &[T])> {
        let pages = (0..).step_by(PAGE).zip(&self.pages);
        let changed = pages.filter(move |(_, page)| page.edits > edits);
        changed.map(|(start, page)| (start, &page.values[..]))
    }
}

/// A number that nothing else has.
fn next_edit() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}
