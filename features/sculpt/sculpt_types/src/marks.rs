/// Tells which items of a list were already seen, without forgetting them one by one.
#[derive(Clone, Debug, Default)]
pub(crate) struct Marks {
    /// The round where each item was seen the last time.
    rounds: Vec<u32>,
    round: u32,
}

impl Marks {
    /// Nothing was seen yet.
    ///
    /// # Arguments
    ///
    /// * `count` - How many items there are.
    pub fn new(count: usize) -> Self {
        Self {
            rounds: vec![0; count],
            round: 0,
        }
    }

    /// Those of some items that come for the first time, in the same order.
    ///
    /// # Arguments
    ///
    /// * `items` - The items, some of them several times.
    pub fn once(&mut self, items: impl IntoIterator<Item = u32>) -> Vec<u32> {
        if self.round == u32::MAX {
            *self = Self::new(self.rounds.len());
        }
        self.round += 1;
        let is_new = |item: &u32| {
            let last = std::mem::replace(&mut self.rounds[*item as usize], self.round);
            last != self.round
        };
        items.into_iter().filter(is_new).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_item_comes_once_in_each_round() {
        let mut marks = Marks::new(4);
        assert_eq!(marks.once([3, 1, 3, 1, 0]), [3, 1, 0]);
        assert_eq!(marks.once([1, 1]), [1]);
        marks.round = u32::MAX;
        assert_eq!(marks.once([2, 2, 1]), [2, 1]);
    }
}
