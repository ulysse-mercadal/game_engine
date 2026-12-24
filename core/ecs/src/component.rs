use crate::schema::Schema;
use crate::storage::{AnyColumn, Column, SavedRow};
use crate::tick::Tick;
use atomic_refcell::AtomicRefCell;
use bevy_reflect::{GetTypeRegistration, Reflect, Typed};
use std::any::{TypeId, type_name};

/// Untyped component data, used to save scenes and migrate components.
pub type Value = serde_json::Value;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct MigrationError(pub String);

/// Data attached to an entity. Implement it with `#[derive(Component)]`.
pub trait Component:
    Reflect + Typed + GetTypeRegistration + Default + Send + Sync + 'static
{
    /// Stable name, used in scenes and to find the data again after a reload.
    const ID: &'static str;
    const VERSION: u32;

    fn schema() -> Schema;

    /// Converts data saved by version `from`. Fields that only appeared or
    /// disappeared are already handled, renames and unit changes are not.
    fn migrate(_from: u32, old: Value) -> Result<Value, MigrationError> {
        Ok(old)
    }
}

type LoadColumn = fn(Vec<SavedRow>, u32, Tick) -> Result<Box<dyn AnyColumn>, String>;

/// Everything the world needs to know about a component type.
#[derive(Clone, Copy)]
pub struct ComponentDescriptor {
    pub id: &'static str,
    pub version: u32,
    pub schema: Schema,
    pub(crate) type_id: TypeId,
    pub(crate) type_name: &'static str,
    pub(crate) new_column: fn() -> Box<dyn AnyColumn>,
    pub(crate) load_column: LoadColumn,
}

impl ComponentDescriptor {
    pub fn of<T: Component>() -> Self {
        Self {
            id: T::ID,
            version: T::VERSION,
            schema: T::schema(),
            type_id: TypeId::of::<T>(),
            type_name: type_name::<T>(),
            new_column: || Box::new(AtomicRefCell::new(Column::<T>::default())),
            load_column: |rows, from, tick| {
                let column = Column::<T>::load(rows, from, tick)?;
                Ok(Box::new(AtomicRefCell::new(column)))
            },
        }
    }

    /// Whether the registered component is exactly `T`, as this code knows it.
    pub(crate) fn describes<T: Component>(&self) -> bool {
        self.schema == T::schema() && self.version == T::VERSION && self.id == T::ID
    }

    pub(crate) fn is_same_definition(&self, other: &Self) -> bool {
        self.schema == other.schema && self.version == other.version
    }
}
