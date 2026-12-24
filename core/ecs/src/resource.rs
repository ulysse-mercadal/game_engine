use crate::schema::Schema;
use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use std::any::Any;
use std::collections::HashMap;

/// Data that exists once in a world, outside of any entity.
///
/// Implement it with `#[derive(Resource)]`.
pub trait Resource: Send + Sync + 'static {
    /// Stable name, unique across the engine and its plugins.
    const ID: &'static str;

    fn schema() -> Schema;
}

struct Entry {
    schema: Schema,
    value: Box<dyn Any + Send + Sync>,
}

impl Entry {
    fn new<R: Resource>(value: R) -> Self {
        Self {
            schema: R::schema(),
            value: Box::new(AtomicRefCell::new(value)),
        }
    }

    /// `None` if the value is of another type, or of an older version of `R`
    /// left by a plugin that was reloaded since.
    fn cell<R: Resource>(&self) -> Option<&AtomicRefCell<R>> {
        if self.schema != R::schema() {
            return None;
        }
        self.value.downcast_ref()
    }

    fn into_inner<R: Resource>(self) -> Option<R> {
        self.cell::<R>()?;
        let cell = self.value.downcast::<AtomicRefCell<R>>().ok()?;
        Some(cell.into_inner())
    }
}

#[derive(Default)]
pub(crate) struct Resources {
    values: HashMap<&'static str, Entry>,
}

impl Resources {
    pub fn insert<R: Resource>(&mut self, value: R) -> Option<R> {
        self.values.insert(R::ID, Entry::new(value))?.into_inner()
    }

    pub fn remove<R: Resource>(&mut self) -> Option<R> {
        self.cell::<R>()?;
        self.values.remove(R::ID)?.into_inner()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.values.contains_key(id)
    }

    pub fn remove_by_id(&mut self, id: &str) -> bool {
        self.values.remove(id).is_some()
    }

    pub fn get<R: Resource>(&self) -> Option<AtomicRef<'_, R>> {
        let cell = self.cell::<R>()?;
        Some(
            cell.try_borrow()
                .unwrap_or_else(|_| already_borrowed(R::ID)),
        )
    }

    pub fn get_mut<R: Resource>(&self) -> Option<AtomicRefMut<'_, R>> {
        let cell = self.cell::<R>()?;
        let guard = cell.try_borrow_mut();
        Some(guard.unwrap_or_else(|_| already_borrowed(R::ID)))
    }

    fn cell<R: Resource>(&self) -> Option<&AtomicRefCell<R>> {
        self.values.get(R::ID)?.cell()
    }
}

fn already_borrowed(id: &str) -> ! {
    panic!("resource `{id}` is already borrowed")
}
