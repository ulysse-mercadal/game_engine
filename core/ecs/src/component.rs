use crate::entity::Entity;
use crate::error::EcsError;
use crate::panic::catch_panic;
use crate::persist::{Converted, check_savable, convert, from_value, registry_of, to_value};
use crate::relation::{OnTargetDespawn, RelationRule};
use crate::schema::{Definition, Schema};
use crate::storage::{AnyColumn, Column, SavedRow};
use crate::tick::Tick;
use crate::world::{World, invalid_value};
use atomic_refcell::AtomicRefCell;
use bevy_reflect::{GetTypeRegistration, PartialReflect, Reflect, TypeInfo, Typed};
use std::any::{TypeId, type_name};

/// Untyped component data, used to save scenes and migrate components.
pub type Value = serde_json::Value;

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct MigrationError(pub String);

/// Data attached to an entity. Implement it with `#[derive(Component)]`.
///
/// Components are saved through reflection, in scenes and each time a plugin is
/// reloaded. Fields marked `#[reflect(ignore)]` are not saved and go back to
/// their default value: use it for caches and handles. Every other field must be
/// serializable, and maps need keys that can be written as text. A struct inside of a list,
/// an option, a map, a set or an enum needs `#[reflect(Default)]`, which gives a value to the
/// fields that were not saved.
pub trait Component:
    Reflect + Typed + GetTypeRegistration + Default + Send + Sync + 'static
{
    /// Stable name, used in scenes and to find the data again after a reload.
    const ID: &'static str;
    const VERSION: u32;

    const SCHEMA: Schema;

    /// Set for a [`Relation`](crate::Relation).
    const RELATION: Option<RelationRule<Self>> = None;

    /// Whether queries see it on an entity that is [`Inactive`](crate::Inactive). For
    /// what describes the entity rather than what it does.
    const ALWAYS_ACTIVE: bool = false;

    /// Whether it is left out of scenes, prefabs and copies. For what systems can make
    /// again.
    const TRANSIENT: bool = false;

    /// Converts data saved by version `from`. Fields that only appeared or
    /// disappeared are already handled, renames and unit changes are not. Neither is a field
    /// that appeared in a variant of an enum.
    ///
    /// # Arguments
    ///
    /// * `from` - Version that saved the data.
    /// * `old` - The data.
    ///
    /// # Errors
    ///
    /// Fails if the data cannot be converted.
    fn migrate(_from: u32, old: Value) -> Result<Value, MigrationError> {
        Ok(old)
    }
}

type LoadColumn = fn(Vec<SavedRow>, u32, Tick) -> Result<Box<dyn AnyColumn>, String>;

type InsertValue = fn(&mut World, Entity, Value) -> Result<(), EcsError>;
type Inspect = fn(&World, Entity, &mut dyn FnMut(&dyn PartialReflect)) -> bool;
type Edit = fn(&mut World, Entity, &mut dyn FnMut(&mut dyn PartialReflect) -> bool) -> bool;
type Convert = fn(Value, u32, &dyn Fn(Entity) -> Entity) -> Result<Converted, String>;

/// Turns a component into what [`World::insert_value`] takes.
///
/// # Arguments
///
/// * `component` - The component.
///
/// # Errors
///
/// Fails if a part of the component cannot be saved.
pub fn value_of<T: Component>(component: &T) -> Result<Value, String> {
    to_value(component, &registry_of::<T>())
}

/// The opposite of [`value_of`]. Fields that are missing get their default value.
///
/// # Arguments
///
/// * `value` - The value.
///
/// # Errors
///
/// Fails if the value does not have the shape of the component.
pub fn component_from<T: Component>(value: Value) -> Result<T, String> {
    from_value(value, &registry_of::<T>())
}

/// Everything the world needs to know about a component type.
#[derive(Clone, Copy)]
pub struct ComponentDescriptor {
    pub id: &'static str,
    pub version: u32,
    pub schema: Schema,
    /// The fields and their types.
    pub type_info: fn() -> &'static TypeInfo,
    /// What a new component holds.
    pub default_value: fn() -> Result<Value, String>,
    pub(crate) relation: Option<OnTargetDespawn>,
    pub(crate) is_always_active: bool,
    pub(crate) is_transient: bool,
    pub(crate) type_id: TypeId,
    pub(crate) type_name: &'static str,
    pub(crate) new_column: fn() -> Box<dyn AnyColumn>,
    pub(crate) load_column: LoadColumn,
    pub(crate) insert_value: InsertValue,
    pub(crate) convert: Convert,
    pub(crate) inspect: Inspect,
    pub(crate) edit: Edit,
    pub(crate) check_savable: fn() -> Result<(), String>,
}

impl ComponentDescriptor {
    /// Describes a component from its Rust type.
    pub fn of<T: Component>() -> Self {
        Self {
            id: T::ID,
            version: T::VERSION,
            schema: T::SCHEMA,
            type_info: T::type_info,
            default_value: || value_of(&catch_panic(T::default)?),
            relation: T::RELATION.map(|rule| rule.on_target_despawn),
            is_always_active: T::ALWAYS_ACTIVE,
            is_transient: T::TRANSIENT,
            type_id: TypeId::of::<T>(),
            type_name: type_name::<T>(),
            new_column: || Box::new(AtomicRefCell::new(Column::<T>::default())),
            load_column: |rows, from, tick| {
                let column = Column::<T>::load(rows, from, tick)?;
                Ok(Box::new(AtomicRefCell::new(column)))
            },
            insert_value: |world, entity, value| {
                let value = from_value::<T>(value, &registry_of::<T>());
                let value = value.map_err(|message| invalid_value(T::ID, message))?;
                world.insert(entity, value).map(|_| ())
            },
            convert: convert::<T>,
            inspect: |world, entity, look| {
                let component = world.get::<T>(entity);
                component.map(|component| look(&*component)).is_some()
            },
            edit: |world, entity, change| world.edit::<T>(entity, change),
            check_savable: check_savable::<T>,
        }
    }

    /// Whether the registered component is exactly `T`, as this code knows it.
    pub fn describes<T: Component>(&self) -> bool {
        self.schema == T::SCHEMA && self.version == T::VERSION && self.id == T::ID
    }

    /// Whether it links to another entity, see [`Relation`](crate::Relation).
    pub fn is_relation(&self) -> bool {
        self.relation.is_some()
    }

    /// What identifies this version of the component.
    pub fn definition(&self) -> Definition {
        Definition::new("component", self.id, self.schema)
    }

    /// Whether both were built from the same definition, so that one can read the
    /// storage of the other.
    ///
    /// # Arguments
    ///
    /// * `other` - The other description.
    pub fn is_same_definition(&self, other: &Self) -> bool {
        self.schema == other.schema && self.version == other.version
    }

    /// Whether both describe the same Rust type, maybe under another id.
    ///
    /// # Arguments
    ///
    /// * `other` - The other description.
    pub fn is_same_type(&self, other: &Self) -> bool {
        self.type_id == other.type_id
    }
}
