use engine_api::ecs::Value;

/// How the items of a list are changed. The same change can be made to other lists.
#[derive(Clone, Debug, PartialEq)]
pub enum ListChange {
    /// At the end.
    Add(Value),
    Remove(usize),
    /// `to` is the position once the item has moved.
    Move {
        from: usize,
        to: usize,
    },
}

impl ListChange {
    /// Makes the change. Does nothing to a list that is too short.
    ///
    /// # Arguments
    ///
    /// * `items` - The items of the list.
    pub fn apply(&self, items: &mut Vec<Value>) {
        match *self {
            Self::Add(ref item) => items.push(item.clone()),
            Self::Remove(index) if index < items.len() => {
                items.remove(index);
            }
            Self::Move { from, to } if from.max(to) < items.len() => {
                let item = items.remove(from);
                items.insert(to, item);
            }
            Self::Remove(_) | Self::Move { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_that_is_too_short_is_left_alone() {
        let changed = |change: ListChange| {
            let mut items = vec![Value::from(1), Value::from(2), Value::from(3)];
            change.apply(&mut items);
            Value::from(items).to_string()
        };
        assert_eq!(changed(ListChange::Move { from: 0, to: 2 }), "[2,3,1]");
        assert_eq!(changed(ListChange::Move { from: 2, to: 0 }), "[3,1,2]");
        assert_eq!(changed(ListChange::Move { from: 2, to: 3 }), "[1,2,3]");
        assert_eq!(changed(ListChange::Remove(1)), "[1,3]");
        assert_eq!(changed(ListChange::Remove(3)), "[1,2,3]");
        assert_eq!(changed(ListChange::Add(4.into())), "[1,2,3,4]");
    }
}
