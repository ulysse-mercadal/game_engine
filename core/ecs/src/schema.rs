use crate::component::Component;
use crate::event::Event;
use crate::resource::Resource;
use std::any::type_name;

/// Identifies one compilation of a type's definition.
///
/// Rust gives a type the same `TypeId` after its fields change. Its layout also
/// depends on types that no macro can see, such as those of its private fields.
/// So the schema changes each time the crate that defines the type is compiled:
/// two libraries that agree on it were built from the very same definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Schema(u64);

/// Version of a type that some code was built against. Libraries that use the same
/// type must agree on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Definition {
    /// What the type is for, such as "component". Two kinds may use the same name.
    pub kind: &'static str,
    pub name: &'static str,
    pub schema: Schema,
}

impl Definition {
    /// Definition of a component.
    pub fn component<T: Component>() -> Self {
        Self::new("component", T::ID, T::SCHEMA)
    }

    /// Definition of a resource.
    pub fn resource<R: Resource>() -> Self {
        Self::new("resource", R::ID, R::SCHEMA)
    }

    /// Definition of an event.
    pub fn event<E: Event>() -> Self {
        Self::new("event", type_name::<E>(), E::SCHEMA)
    }

    /// Makes a definition from its parts.
    ///
    /// # Arguments
    ///
    /// * `kind` - What it is, such as `component`.
    /// * `name` - What identifies it among those of its kind.
    /// * `schema` - Version of the type.
    pub const fn new(kind: &'static str, name: &'static str, schema: Schema) -> Self {
        Self { kind, name, schema }
    }

    /// Whether both are the same type, compiled another time.
    ///
    /// # Arguments
    ///
    /// * `other` - The definition to compare with.
    pub fn is_other_version_of(&self, other: &Self) -> bool {
        self.kind == other.kind && self.name == other.name && self.schema != other.schema
    }
}

impl Schema {
    /// Makes the version of a type. The derive macros do it.
    ///
    /// # Arguments
    ///
    /// * `token` - What [`unique_token!`](crate::unique_token) gives in the crate that defines the type.
    pub const fn new(token: u64) -> Self {
        Self(token)
    }
}
