/// What is drawn in another way after a change of a surface. Each one can be there several times.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SculptChange {
    /// The vertices with another place, or another normal.
    pub moved: Vec<u32>,
    /// The vertices with another color.
    pub colored: Vec<u32>,
    /// The vertices with another mask.
    pub masked: Vec<u32>,
    /// The faces with another group.
    pub grouped: Vec<u32>,
}

impl SculptChange {
    /// Whether all looks the same.
    pub fn is_empty(&self) -> bool {
        let lists = [&self.moved, &self.colored, &self.masked, &self.grouped];
        lists.iter().all(|list| list.is_empty())
    }

    /// Adds what changed next.
    ///
    /// # Arguments
    ///
    /// * `next` - The other change.
    pub fn extend(&mut self, next: Self) {
        self.moved.extend(next.moved);
        self.colored.extend(next.colored);
        self.masked.extend(next.masked);
        self.grouped.extend(next.grouped);
    }
}
