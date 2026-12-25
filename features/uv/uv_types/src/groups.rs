/// Elements that are joined two by two, to find which ones are together.
pub struct Groups {
    parents: Vec<u32>,
}

impl Groups {
    /// Each element is alone in its group.
    ///
    /// # Arguments
    ///
    /// * `count` - How many elements there are.
    pub fn new(count: usize) -> Self {
        Self {
            parents: (0..count as u32).collect(),
        }
    }

    /// Makes a single group from those of two elements. The lowest element stands for it, whatever
    /// the order they are joined in.
    ///
    /// # Arguments
    ///
    /// * `one` - An element of the first group.
    /// * `other` - An element of the second one.
    pub fn join(&mut self, one: u32, other: u32) {
        let (one, other) = (self.find(one), self.find(other));
        self.parents[one.max(other) as usize] = one.min(other);
    }

    /// The element that stands for the group of this one.
    ///
    /// # Arguments
    ///
    /// * `element` - The number of the element.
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
    ///
    /// # Arguments
    ///
    /// * `elements` - The elements to group.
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
