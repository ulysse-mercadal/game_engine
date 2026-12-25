use ecs::{Resource, Schema, drop_safely};
use std::any::Any;
use std::collections::HashMap;

/// Values of any type, one of each, for what does not belong to a world.
#[derive(Default)]
pub struct ResourceMap {
    entries: HashMap<&'static str, Entry>,
}

struct Entry {
    schema: Schema,
    value: Box<dyn Any + Send + Sync>,
}

impl ResourceMap {
    /// Adds a value, or replaces the one of the same type.
    ///
    /// # Arguments
    ///
    /// * `value` - The value.
    pub fn insert<R: Resource>(&mut self, value: R) {
        let entry = Entry {
            schema: R::SCHEMA,
            value: Box::new(value),
        };
        drop_safely(self.entries.insert(R::ID, entry));
    }

    /// `None` if nobody wrote it, or if its type was compiled again since.
    pub fn get<R: Resource>(&self) -> Option<&R> {
        let entry = self.entries.get(R::ID);
        let current = entry.filter(|entry| entry.schema == R::SCHEMA)?;
        current.value.downcast_ref()
    }

    /// Adds the default value if there is none.
    pub fn get_or_default<R: Resource + Default>(&mut self) -> &mut R {
        if self.get::<R>().is_none() {
            self.insert(R::default());
        }
        let entry = self.entries.get_mut(R::ID);
        let value = entry.and_then(|entry| entry.value.downcast_mut());
        value.expect("it was just added")
    }

    /// Takes a value out, usually to write it again. `None` if there is none, or if its
    /// type was compiled again since, in which case it stays.
    pub fn remove<R: Resource>(&mut self) -> Option<R> {
        self.get::<R>()?;
        let entry = self.entries.remove(R::ID)?;
        entry.value.downcast().ok().map(|value| *value)
    }

    /// Forgets the values whose id is refused.
    ///
    /// # Arguments
    ///
    /// * `keep` - Tells whether to keep the value that has an id.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        let removed = self.entries.extract_if(|id, _| !keep(id));
        removed.for_each(drop_safely);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, Debug, Default, PartialEq)]
    #[resource(id = "test.count")]
    struct Count(u32);

    /// The same type, compiled another time.
    #[derive(Resource, Debug, Default, PartialEq)]
    #[resource(id = "test.count")]
    struct NewCount(u32);

    #[test]
    fn a_value_of_an_older_type_is_forgotten() {
        let mut map = ResourceMap::default();
        map.get_or_default::<Count>().0 = 3;
        assert_eq!(map.get(), Some(&Count(3)));
        assert_eq!(map.get::<NewCount>(), None);
        assert_eq!(map.get_or_default::<NewCount>(), &NewCount(0));
        assert_eq!(map.remove::<Count>(), None);
        assert_eq!(map.remove(), Some(NewCount(0)));
    }
}
