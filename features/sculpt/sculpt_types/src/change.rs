/// The vertices that are drawn in another way after a change of a surface. One can be there several times.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SculptChange {
    /// Those with another place, or another normal.
    pub moved: Vec<u32>,
    /// Those with another mask.
    pub masked: Vec<u32>,
}

impl SculptChange {
    /// Whether all looks the same.
    pub fn is_empty(&self) -> bool {
        self.moved.is_empty() && self.masked.is_empty()
    }

    /// Adds what changed next.
    ///
    /// # Arguments
    ///
    /// * `next` - The other change.
    pub fn extend(&mut self, next: Self) {
        self.moved.extend(next.moved);
        self.masked.extend(next.masked);
    }
}
