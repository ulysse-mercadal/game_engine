use crate::panic::drop_safely;
use crate::schema::Schema;
use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use std::any::Any;
use std::collections::{HashMap, HashSet};

/// Data that exists once in a world, outside of any entity.
///
/// Implement it with `#[derive(Resource)]`.
pub trait Resource: Send + Sync + 'static {
    /// Stable name, unique across the engine and its plugins.
    const ID: &'static str;

    const SCHEMA: Schema;
}

struct Entry {
    schema: Schema,
    value: Box<dyn Any + Send + Sync>,
}

impl Entry {
    /// Stores a value with its type.
    ///
    /// # Arguments
    ///
    /// * `value` - The value.
    fn new<R: Resource>(value: R) -> Self {
        Self {
            schema: R::SCHEMA,
            value: Box::new(AtomicRefCell::new(value)),
        }
    }

    /// `None` if the value is of another type, or of an older version of `R`
    /// left by a plugin that was reloaded since.
    fn cell<R: Resource>(&self) -> Option<&AtomicRefCell<R>> {
        if self.schema != R::SCHEMA {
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
    /// Resources that belong to a plugin.
    declared: HashSet<&'static str>,
    /// Refuses to add or remove the resources that are not declared.
    pub closed: bool,
}

impl Resources {
    /// Allows a resource to be added even when only declared ones are accepted.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the resource.
    pub fn declare(&mut self, id: &'static str) {
        self.declared.insert(id);
    }

    /// Adds a resource, and returns the one that it replaces. `None` if there was none, or
    /// if it was left by another version of its type.
    ///
    /// # Arguments
    ///
    /// * `value` - The resource.
    ///
    /// # Panics
    ///
    /// Panics if resources must be declared, and this one was not.
    pub fn insert<R: Resource>(&mut self, value: R) -> Option<R> {
        self.check_declared(R::ID);
        self.values.insert(R::ID, Entry::new(value))?.into_inner()
    }

    /// Takes a resource out. `None` if it is not there, or was left by another version of
    /// its type.
    ///
    /// # Panics
    ///
    /// Panics if resources must be declared, and this one was not.
    pub fn remove<R: Resource>(&mut self) -> Option<R> {
        self.check_declared(R::ID);
        self.cell::<R>()?;
        self.values.remove(R::ID)?.into_inner()
    }

    /// Whether a resource is there.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the resource.
    pub fn contains(&self, id: &str) -> bool {
        self.values.contains_key(id)
    }

    /// Removes a resource, and returns whether it was there. It also has to be declared
    /// again.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the resource.
    pub fn remove_by_id(&mut self, id: &str) -> bool {
        self.declared.remove(id);
        let removed = self.values.remove(id);
        let was_there = removed.is_some();
        drop_safely(removed);
        was_there
    }

    /// Refuses a resource that nothing declared, once only declared ones are allowed.
    ///
    /// # Arguments
    ///
    /// * `id` - Id of the resource.
    ///
    /// # Panics
    ///
    /// Panics if the resource is refused.
    fn check_declared(&self, id: &str) {
        assert!(
            !self.closed || self.declared.contains(id),
            "resource `{id}` was not declared by any plugin"
        );
    }

    /// Borrows a resource. `None` if it is not there, or was left by another version of
    /// its type.
    ///
    /// # Panics
    ///
    /// Panics if something is changing it.
    pub fn get<R: Resource>(&self) -> Option<AtomicRef<'_, R>> {
        let cell = self.cell::<R>()?;
        Some(
            cell.try_borrow()
                .unwrap_or_else(|_| already_borrowed(R::ID)),
        )
    }

    /// Borrows a resource, to change it. `None` if it is not there, or was left by another
    /// version of its type.
    ///
    /// # Panics
    ///
    /// Panics if something else is using it.
    pub fn get_mut<R: Resource>(&self) -> Option<AtomicRefMut<'_, R>> {
        let cell = self.cell::<R>()?;
        let guard = cell.try_borrow_mut();
        Some(guard.unwrap_or_else(|_| already_borrowed(R::ID)))
    }

    fn cell<R: Resource>(&self) -> Option<&AtomicRefCell<R>> {
        self.values.get(R::ID)?.cell()
    }
}

/// Stops a system that asks for a resource that another one is using.
///
/// # Arguments
///
/// * `id` - Id of the resource.
fn already_borrowed(id: &str) -> ! {
    panic!("resource `{id}` is already borrowed")
}
