/// Elements that are joined two by two, to find which ones are together.
pub struct Groups {
    parents: Vec<u32>,
}

impl Groups {
    pub fn new(count: usize) -> Self {
        Self {
            parents: (0..count as u32).collect(),
        }
    }

    pub fn join(&mut self, one: u32, other: u32) {
        let (one, other) = (self.find(one), self.find(other));
        // The lowest one stands for its group, whatever the order they are joined in.
        self.parents[one.max(other) as usize] = one.min(other);
    }

    /// The element that stands for the group of this one.
    pub fn find(&mut self, element: u32) -> u32 {
        let mut element = element;
        while self.parents[element as usize] != element {
            let above = self.parents[self.parents[element as usize] as usize];
            self.parents[element as usize] = above;
            element = above;
        }
        element
    }

    /// The groups of some elements, in the order they come.
    pub fn lists(&mut self, elements: &[u32]) -> Vec<Vec<u32>> {
        let mut positions = vec![usize::MAX; self.parents.len()];
        let mut lists: Vec<Vec<u32>> = Vec::new();
        for element in elements {
            let position = &mut positions[self.find(*element) as usize];
            if *position == usize::MAX {
                *position = lists.len();
                lists.push(Vec::new());
            }
            lists[*position].push(*element);
        }
        lists
    }
}
