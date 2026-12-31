//! Conversion of components to and from untyped values.

use crate::component::{Component, Value};
use crate::entity::Entity;
use crate::panic::catch_panic;
use crate::shorten::shorten_lists;
use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::serde::{
    ReflectDeserializerProcessor, ReflectSerializerProcessor, TypedReflectDeserializer,
    TypedReflectSerializer,
};
use bevy_reflect::std_traits::ReflectDefault;
use bevy_reflect::{
    NamedField, PartialReflect, ReflectDeserialize, ReflectRef, ReflectSerialize, TypeInfo,
    TypeRegistration, TypeRegistry, UnnamedField,
};
use serde::de::value::SeqDeserializer;
use serde::de::{DeserializeSeed, Deserializer, Error};
use serde::{Deserialize, Serialize, Serializer};
use std::any::TypeId;
use std::collections::HashSet;

/// Registry limited to `T` and the types of its fields.
///
/// It is built when needed rather than shared, so it can never hold a type from
/// an older version of a plugin.
pub fn registry_of<T: Component>() -> TypeRegistry {
    let mut registry = TypeRegistry::empty();
    registry.register::<T>();
    registry
}

/// Turns a component into a value that can be saved.
///
/// Goes through a text, where a `f32` is as short as it can be: 0.4 stays 0.4. Turned
/// into a `f64`, it would be 0.4000000059604645.
///
/// # Arguments
///
/// * `component` - The component.
/// * `registry` - The types that the component contains.
///
/// # Errors
///
/// Fails if a part of the component cannot be saved.
pub fn to_value<T: Component>(component: &T, registry: &TypeRegistry) -> Result<Value, String> {
    let component = component.as_partial_reflect();
    let processor = Processor::default();
    let serializer = TypedReflectSerializer::with_processor(component, registry, &processor);
    let text = serde_json::to_string(&serializer).map_err(|error| error.to_string())?;
    let mut value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    visit(&mut value, T::type_info(), registry, &mut sort_set);
    Ok(value)
}

/// Rebuilds a component. Unknown fields are dropped, missing ones keep their
/// default value.
///
/// # Arguments
///
/// * `value` - The value.
/// * `registry` - The types that the component contains.
///
/// # Errors
///
/// Fails if the value does not have the shape of the component, or if the code of the
/// component panics.
pub fn from_value<T: Component>(value: Value, registry: &TypeRegistry) -> Result<T, String> {
    read_value(value, registry, &mut Processor::default())
}

/// Brings a value to the current version of its component, and replaces each entity
/// in it.
///
/// # Arguments
///
/// * `value` - The value.
/// * `from` - Version that saved the value.
/// * `entities` - Gives the entity that replaces another one.
///
/// # Errors
///
/// Fails if the value cannot be migrated or read.
pub fn convert<T: Component>(
    value: Value,
    from: u32,
    entities: &dyn Fn(Entity) -> Entity,
) -> Result<Converted, String> {
    let registry = registry_of::<T>();
    let value = migrate::<T>(value, from)?;
    let mut processor = Processor {
        entities: Some(entities),
    };
    let component = read_value::<T>(value, &registry, &mut processor)?;
    Ok(Converted {
        value: to_value(&component, &registry)?,
        target: T::RELATION.map(|rule| (rule.target)(&component)),
    })
}

pub struct Converted {
    pub value: Value,
    /// Set for a relation.
    pub target: Option<Entity>,
}

/// Brings a value to the current version of its component.
///
/// # Arguments
///
/// * `value` - The value.
/// * `from` - Version that saved the value.
///
/// # Errors
///
/// Fails if the migration refuses the value or panics.
pub fn migrate<T: Component>(value: Value, from: u32) -> Result<Value, String> {
    if from == T::VERSION {
        return Ok(value);
    }
    catch_panic(|| T::migrate(from, value))?.map_err(|error| error.to_string())
}

/// Rebuilds a component, see [`from_value`].
///
/// # Arguments
///
/// * `value` - The value.
/// * `registry` - The types that the component contains.
/// * `processor` - What reads the types that have a format of their own.
fn read_value<T: Component>(
    mut value: Value,
    registry: &TypeRegistry,
    processor: &mut Processor<'_>,
) -> Result<T, String> {
    visit(
        &mut value,
        T::type_info(),
        registry,
        &mut drop_unknown_fields,
    );

    let registration = registry
        .get(std::any::TypeId::of::<T>())
        .ok_or("the registry was made for another type")?;
    let seed = TypedReflectDeserializer::with_processor(registration, registry, processor);
    let saved = seed.deserialize(value).map_err(|error| error.to_string())?;

    catch_panic(|| {
        let mut component = T::default();
        shorten_lists(component.as_partial_reflect_mut(), &*saved);
        let applied = component.try_apply(&*saved);
        applied
            .map(|()| component)
            .map_err(|error| error.to_string())
    })?
}

/// Finds the types that cannot be saved, before any data depends on it.
///
/// # Errors
///
/// Fails if a type cannot be written, if one could not get new fields later, or if the
/// default value cannot be read back.
pub fn check_savable<T: Component>() -> Result<(), String> {
    let registry = registry_of::<T>();
    registry.iter().try_for_each(check_type)?;
    check_defaults(TypeId::of::<T>(), &registry)?;
    let component = catch_panic(T::default)?;
    from_value::<T>(to_value(&component, &registry)?, &registry).map(drop)
}

/// Looks at a single type, the registry also holds those of its fields.
///
/// # Arguments
///
/// * `registration` - The type.
fn check_type(registration: &TypeRegistration) -> Result<(), String> {
    let info = registration.type_info();
    let is_savable = registration.data::<ReflectSerialize>().is_some()
        && registration.data::<ReflectDeserialize>().is_some();
    match info {
        TypeInfo::Opaque(_) if !is_savable => {
            Err(format!("`{}` cannot be serialized", info.type_path()))
        }
        TypeInfo::Map(map) if !map.key_info().is_none_or(is_text) => {
            let key = map.key_ty().path();
            Err(format!(
                "`{key}` cannot be the key of a map, it is not a text"
            ))
        }
        _ => Ok(()),
    }
}

/// Refuses a struct that would be made again without a value to start from, and has no
/// default one. Data saved before it gets a new field could then not be read.
///
/// # Arguments
///
/// * `component` - The type of the component.
/// * `registry` - The types that the component contains.
fn check_defaults(component: TypeId, registry: &TypeRegistry) -> Result<(), String> {
    let mut seen = HashSet::new();
    let mut waiting = vec![(component, false)];
    while let Some((id, is_made_again)) = waiting.pop() {
        let registration = registry.get(id).filter(|registration| {
            registration.data::<ReflectSerialize>().is_none() && seen.insert((id, is_made_again))
        });
        let Some(registration) = registration else {
            continue;
        };
        let info = registration.type_info();
        let has_default = registration.data::<ReflectDefault>().is_some();
        if is_made_again && !has_default && matches!(info, TypeInfo::Struct(_)) {
            let path = info.type_path();
            return Err(format!(
                "`{path}` needs `#[reflect(Default)]`, for its fields that were not saved"
            ));
        }
        let makes_again = matches!(
            info,
            TypeInfo::List(_) | TypeInfo::Map(_) | TypeInfo::Set(_) | TypeInfo::Enum(_)
        );
        let parts = parts_of(info).into_iter();
        waiting.extend(parts.map(|part| (part, is_made_again || makes_again)));
    }
    Ok(())
}

/// The types that a type directly contains, without the keys of a map, which are not
/// structs.
///
/// # Arguments
///
/// * `info` - What reflection knows about the type.
fn parts_of(info: &'static TypeInfo) -> Vec<TypeId> {
    match info {
        TypeInfo::Struct(info) => info.iter().map(NamedField::type_id).collect(),
        TypeInfo::TupleStruct(info) => info.iter().map(UnnamedField::type_id).collect(),
        TypeInfo::Tuple(info) => info.iter().map(UnnamedField::type_id).collect(),
        TypeInfo::List(info) => vec![info.item_ty().id()],
        TypeInfo::Array(info) => vec![info.item_ty().id()],
        TypeInfo::Map(info) => vec![info.value_ty().id()],
        TypeInfo::Set(info) => vec![info.value_ty().id()],
        TypeInfo::Enum(info) => info.iter().flat_map(parts_of_variant).collect(),
        TypeInfo::Opaque(_) => Vec::new(),
    }
}

/// The types that a variant of an enum directly contains.
///
/// # Arguments
///
/// * `variant` - The variant.
fn parts_of_variant(variant: &VariantInfo) -> Vec<TypeId> {
    match variant {
        VariantInfo::Struct(info) => info.iter().map(NamedField::type_id).collect(),
        VariantInfo::Tuple(info) => info.iter().map(UnnamedField::type_id).collect(),
        VariantInfo::Unit(_) => Vec::new(),
    }
}

/// Whether JSON can write the type as the key of an object.
///
/// # Arguments
///
/// * `key` - The type of the key.
fn is_text(key: &'static TypeInfo) -> bool {
    match key {
        TypeInfo::Opaque(_) => true,
        TypeInfo::Enum(info) => info
            .iter()
            .all(|variant| matches!(variant, VariantInfo::Unit(_))),
        _ => false,
    }
}

/// Removes the fields that the type no longer has, but not those inside of the others.
///
/// # Arguments
///
/// * `value` - The value.
/// * `info` - What reflection knows about its type.
fn drop_unknown_fields(value: &mut Value, info: &'static TypeInfo) {
    let Value::Object(fields) = value else {
        return;
    };
    match info {
        TypeInfo::Struct(info) => fields.retain(|name, _| info.field(name).is_some()),
        TypeInfo::Enum(info) => {
            for (name, value) in fields {
                if let (Some(VariantInfo::Struct(info)), Value::Object(fields)) =
                    (info.variant(name), value)
                {
                    fields.retain(|name, _| info.field(name).is_some());
                }
            }
        }
        _ => {}
    }
}

/// Sets have no order. Without one, the same set could be saved in several ways.
///
/// # Arguments
///
/// * `value` - The value.
/// * `info` - What reflection knows about its type.
fn sort_set(value: &mut Value, info: &'static TypeInfo) {
    if let (Value::Array(items), TypeInfo::Set(_)) = (value, info) {
        items.sort_by_cached_key(Value::to_string);
    }
}

type Visitor<'a> = &'a mut dyn FnMut(&mut Value, &'static TypeInfo);

/// Calls `visitor` on a value, then on all those it contains. Types that have their
/// own way of being saved are left alone.
///
/// # Arguments
///
/// * `value` - The value.
/// * `info` - What reflection knows about its type.
/// * `registry` - The types that the component contains.
/// * `visitor` - What to do with each value.
fn visit(
    value: &mut Value,
    info: &'static TypeInfo,
    registry: &TypeRegistry,
    visitor: Visitor<'_>,
) {
    if registry
        .get_type_data::<ReflectSerialize>(info.type_id())
        .is_some()
    {
        return;
    }
    visitor(value, info);
    match (value, info) {
        (Value::Object(fields), TypeInfo::Struct(info)) => {
            for (name, value) in fields {
                visit_inside(
                    value,
                    info.field(name).and_then(NamedField::type_info),
                    registry,
                    visitor,
                );
            }
        }
        (value, TypeInfo::TupleStruct(info)) => visit_tuple(value, info.iter(), registry, visitor),
        (value, TypeInfo::Tuple(info)) => {
            for (value, field) in items_of(value).iter_mut().zip(info.iter()) {
                visit_inside(value, field.type_info(), registry, visitor);
            }
        }
        (value, TypeInfo::List(info)) => {
            for value in items_of(value) {
                visit_inside(value, info.item_info(), registry, visitor);
            }
        }
        (value, TypeInfo::Array(info)) => {
            for value in items_of(value) {
                visit_inside(value, info.item_info(), registry, visitor);
            }
        }
        (Value::Object(entries), TypeInfo::Map(info)) => {
            for (_, value) in entries {
                visit_inside(value, info.value_info(), registry, visitor);
            }
        }
        (value, TypeInfo::Enum(info)) => visit_enum(value, info, registry, visitor),
        _ => {}
    }
}

/// An option is saved as its content, other enums as `{ "Variant": content }`.
///
/// # Arguments
///
/// * `value` - The value.
/// * `info` - What reflection knows about its type.
/// * `registry` - The types that the component contains.
/// * `visitor` - What to do with each value.
fn visit_enum(
    value: &mut Value,
    info: &'static EnumInfo,
    registry: &TypeRegistry,
    visitor: Visitor<'_>,
) {
    if info.type_path_table().module_path() == Some("core::option") {
        if let (false, Some(VariantInfo::Tuple(some))) = (value.is_null(), info.variant("Some")) {
            visit_tuple(value, some.iter(), registry, visitor);
        }
        return;
    }
    for (name, value) in value.as_object_mut().into_iter().flatten() {
        match info.variant(name) {
            Some(VariantInfo::Tuple(info)) => visit_tuple(value, info.iter(), registry, visitor),
            Some(VariantInfo::Struct(info)) => {
                for (name, value) in value.as_object_mut().into_iter().flatten() {
                    visit_inside(
                        value,
                        info.field(name).and_then(NamedField::type_info),
                        registry,
                        visitor,
                    );
                }
            }
            _ => {}
        }
    }
}

/// Fields of a tuple struct or variant. A single one is saved as the field itself.
///
/// # Arguments
///
/// * `value` - The value.
/// * `fields` - The fields of the type.
/// * `registry` - The types that the component contains.
/// * `visitor` - What to do with each value.
fn visit_tuple(
    value: &mut Value,
    mut fields: impl ExactSizeIterator<Item = &'static UnnamedField>,
    registry: &TypeRegistry,
    visitor: Visitor<'_>,
) {
    if fields.len() == 1 {
        let info = fields.next().and_then(UnnamedField::type_info);
        return visit_inside(value, info, registry, visitor);
    }
    for (value, field) in items_of(value).iter_mut().zip(fields) {
        visit_inside(value, field.type_info(), registry, visitor);
    }
}

/// Calls [`visit`] on a part of a value, if its type is known.
///
/// # Arguments
///
/// * `value` - The value.
/// * `info` - What reflection knows about its type.
/// * `registry` - The types that the component contains.
/// * `visitor` - What to do with each value.
fn visit_inside(
    value: &mut Value,
    info: Option<&'static TypeInfo>,
    registry: &TypeRegistry,
    visitor: Visitor<'_>,
) {
    if let Some(info) = info {
        visit(value, info, registry, visitor);
    }
}

/// The items of a list. Empty for any other value.
///
/// # Arguments
///
/// * `value` - The value.
fn items_of(value: &mut Value) -> &mut [Value] {
    value.as_array_mut().map_or(&mut [], Vec::as_mut_slice)
}

/// Saves floats that JSON cannot represent, infinities and NaN, as text.
#[derive(Default)]
struct Processor<'a> {
    /// Replaces the entities that are read.
    entities: Option<&'a dyn Fn(Entity) -> Entity>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Float {
    Finite(f64),
    Text(String),
}

impl From<f64> for Float {
    fn from(value: f64) -> Self {
        match value.is_finite() {
            true => Self::Finite(value),
            false => Self::Text(value.to_string()),
        }
    }
}

impl Float {
    fn is_finite(&self) -> bool {
        matches!(self, Self::Finite(_))
    }

    fn parse(self) -> Option<f64> {
        match self {
            Self::Finite(value) => Some(value),
            Self::Text(text) => text.parse().ok(),
        }
    }
}

impl ReflectSerializerProcessor for Processor<'_> {
    fn try_serialize<S: Serializer>(
        &self,
        value: &dyn PartialReflect,
        _registry: &TypeRegistry,
        serializer: S,
    ) -> Result<Result<S::Ok, S>, S::Error> {
        let single = value.try_downcast_ref::<f32>().copied().map(f64::from);
        match single.or_else(|| value.try_downcast_ref::<f64>().copied()) {
            Some(float) if !float.is_finite() => Float::from(float).serialize(serializer).map(Ok),
            None if is_vector(value.get_represented_type_info()) => {
                let mut floats = Vec::new();
                push_floats(value, &mut floats);
                if floats.iter().all(|float| float.is_finite()) {
                    return Ok(Err(serializer));
                }
                floats.serialize(serializer).map(Ok)
            }
            _ => Ok(Err(serializer)),
        }
    }
}

/// Whether it is a type of glam. They are saved as a list of all the numbers they hold,
/// without a way to write those that are not finite.
///
/// # Arguments
///
/// * `info` - What reflection knows about its type.
fn is_vector(info: Option<&'static TypeInfo>) -> bool {
    let module = info.and_then(|info| info.type_path_table().module_path());
    module == Some("glam")
}

/// Adds every number that a type of glam holds to a list, in order.
///
/// # Arguments
///
/// * `value` - The vector, the matrix, or a part of it.
/// * `floats` - The list.
fn push_floats(value: &dyn PartialReflect, floats: &mut Vec<Float>) {
    if let Some(float) = value.try_downcast_ref::<f32>() {
        floats.push(Float::from(f64::from(*float)));
    } else if let Some(float) = value.try_downcast_ref::<f64>() {
        floats.push(Float::from(*float));
    } else if let ReflectRef::Struct(parts) = value.reflect_ref() {
        for index in 0..parts.field_len() {
            parts
                .field_at(index)
                .into_iter()
                .for_each(|part| push_floats(part, floats));
        }
    }
}

impl ReflectDeserializerProcessor for Processor<'_> {
    fn try_deserialize<'de, D: Deserializer<'de>>(
        &mut self,
        registration: &TypeRegistration,
        _registry: &TypeRegistry,
        deserializer: D,
    ) -> Result<Result<Box<dyn PartialReflect>, D>, D::Error> {
        if let Some(entities) = self.entities
            && registration.type_info().is::<Entity>()
        {
            let entity = entities(Entity::deserialize(deserializer)?);
            return Ok(Ok(Box::new(entity)));
        }
        if let Some(read) = registration.data::<ReflectDeserialize>()
            && is_vector(Some(registration.type_info()))
        {
            return read_vector(read, deserializer).map(Ok);
        }
        let is_single = registration.type_info().is::<f32>();
        if !is_single && !registration.type_info().is::<f64>() {
            return Ok(Err(deserializer));
        }
        let float = Float::deserialize(deserializer)?.parse();
        let float = float.ok_or_else(|| D::Error::custom("expected a number"))?;
        Ok(Ok(if is_single {
            Box::new(float as f32)
        } else {
            Box::new(float)
        }))
    }
}

/// Reads a type of glam, whose numbers may be written as text.
///
/// # Arguments
///
/// * `read` - What reads the type when it only has numbers.
/// * `deserializer` - Where the value comes from.
fn read_vector<'de, D: Deserializer<'de>>(
    read: &ReflectDeserialize,
    deserializer: D,
) -> Result<Box<dyn PartialReflect>, D::Error> {
    let mut value = Value::deserialize(deserializer)?;
    let has_text = items_of(&mut value).iter().any(Value::is_string);
    if !has_text {
        let read = read.deserialize(value).map_err(D::Error::custom)?;
        return Ok(read.into_partial_reflect());
    }
    let floats = Vec::<Float>::deserialize(value).map_err(D::Error::custom)?;
    let floats: Option<Vec<_>> = floats.into_iter().map(Float::parse).collect();
    let floats = floats.ok_or_else(|| D::Error::custom("expected numbers"))?;
    let floats = SeqDeserializer::<_, serde::de::value::Error>::new(floats.into_iter());
    let read = read.deserialize(floats).map_err(D::Error::custom)?;
    Ok(read.into_partial_reflect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_reflect::Reflect;
    use bevy_reflect::std_traits::ReflectDefault;
    use glam::{Affine3A, DVec2, IVec3, Vec3A};
    use serde_json::json;
    use std::collections::HashSet;

    #[derive(Reflect, Default, Clone, Debug, PartialEq)]
    #[reflect(Default)]
    struct Color {
        red: f32,
        green: f32,
    }

    #[derive(Reflect, Default, Clone, Debug, PartialEq)]
    enum Shape {
        #[default]
        Point,
        Cone {
            angle: f64,
        },
    }

    #[derive(ecs::Component, Reflect, Default, Clone, Debug, PartialEq)]
    #[component(id = "test.light")]
    struct Light {
        range: f32,
        color: Color,
        shape: Shape,
        layers: Vec<Color>,
        tags: HashSet<u32>,
        #[reflect(ignore)]
        cache: u32,
    }

    /// Reads a light saved as text.
    ///
    /// # Arguments
    ///
    /// * `value` - The saved light.
    fn load(value: Value) -> Result<Light, String> {
        from_value(value, &registry_of::<Light>())
    }

    #[test]
    fn component_survives_a_round_trip() {
        let light = Light {
            range: f32::INFINITY,
            color: Color {
                red: 0.1,
                green: f32::NEG_INFINITY,
            },
            shape: Shape::Cone { angle: 0.3 },
            layers: vec![Color::default(); 2],
            tags: HashSet::from([1, 2]),
            cache: 0,
        };
        let value = to_value(&light, &registry_of::<Light>()).unwrap();
        assert_eq!(load(value), Ok(light));

        let broken = Light {
            range: f32::NAN,
            ..Light::default()
        };
        let value = to_value(&broken, &registry_of::<Light>()).unwrap();
        assert!(load(value).unwrap().range.is_nan());
    }

    #[test]
    fn vectors_keep_what_is_not_a_number() {
        #[derive(ecs::Component, Reflect, Default, Clone, Debug, PartialEq)]
        #[component(id = "test.place")]
        struct Place {
            matrix: Affine3A,
            size: DVec2,
            cell: IVec3,
        }

        let place = Place {
            matrix: Affine3A {
                translation: Vec3A::new(1.0, f32::INFINITY, 0.1),
                ..Affine3A::IDENTITY
            },
            size: DVec2::new(f64::NEG_INFINITY, 0.1),
            cell: IVec3::new(1, -2, 3),
        };
        let registry = registry_of::<Place>();
        let value = to_value(&place, &registry).unwrap();
        assert_eq!(value["cell"], json!([1, -2, 3]));
        assert_eq!(value["size"], json!(["-inf", 0.1]));
        assert_eq!(from_value(value, &registry), Ok(place));
        let wrong = json!({ "size": ["far", 1.0] });
        assert!(from_value::<Place>(wrong, &registry).is_err());
    }

    #[test]
    fn added_and_removed_fields_are_tolerated_at_any_depth() {
        let old = json!({
            "range": 3.0,
            "intensity": 1.0,
            "color": { "red": 1.0, "alpha": 0.5 },
            "shape": { "Cone": { "angle": 0.5, "sides": 3 } },
            "layers": [{ "green": 2.0, "alpha": 0.5 }],
        });
        let expected = Light {
            range: 3.0,
            color: Color {
                red: 1.0,
                green: 0.0,
            },
            shape: Shape::Cone { angle: 0.5 },
            layers: vec![Color {
                red: 0.0,
                green: 2.0,
            }],
            ..Light::default()
        };
        assert_eq!(load(old), Ok(expected));
    }

    #[test]
    fn types_with_their_own_format_are_left_alone() {
        #[derive(Reflect, Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[reflect(Serialize, Deserialize)]
        #[serde(rename_all_fields = "camelCase")]
        enum Beam {
            #[default]
            Wide,
            Narrow {
                half_angle: f32,
            },
        }

        #[derive(ecs::Component, Reflect, Default, Clone, Debug, PartialEq)]
        #[component(id = "test.projector")]
        struct Projector {
            beam: Beam,
        }

        let projector = Projector {
            beam: Beam::Narrow { half_angle: 0.5 },
        };
        let registry = registry_of::<Projector>();
        let value = to_value(&projector, &registry).unwrap();
        assert_eq!(from_value(value, &registry), Ok(projector));
    }

    #[test]
    fn sets_are_always_saved_in_the_same_order() {
        let save = |tags: &[u32]| {
            let light = Light {
                tags: tags.iter().copied().collect(),
                ..Light::default()
            };
            to_value(&light, &registry_of::<Light>()).unwrap()
        };
        assert_eq!(save(&[1, 2, 3, 4, 5]), save(&[5, 4, 3, 2, 1]));
    }

    #[test]
    fn what_was_taken_out_of_a_list_does_not_come_back() {
        #[derive(Reflect, Clone, Debug, PartialEq)]
        #[reflect(Default)]
        struct Shelf {
            sizes: Vec<u32>,
        }

        impl Default for Shelf {
            fn default() -> Self {
                Self {
                    sizes: vec![1, 2, 3],
                }
            }
        }

        #[derive(ecs::Component, Reflect, Clone, Debug, PartialEq)]
        #[component(id = "test.shop")]
        struct Shop {
            shelves: Vec<Shelf>,
            best: Option<Shelf>,
        }

        impl Default for Shop {
            fn default() -> Self {
                Self {
                    shelves: vec![Shelf::default(); 2],
                    best: Some(Shelf::default()),
                }
            }
        }

        let shelf = |sizes: &[u32]| Shelf {
            sizes: sizes.to_vec(),
        };
        let registry = registry_of::<Shop>();
        for shelves in [vec![], vec![shelf(&[7])], vec![shelf(&[]); 3]] {
            let shop = Shop {
                shelves,
                best: Some(shelf(&[4])),
            };
            let value = to_value(&shop, &registry).unwrap();
            assert_eq!(from_value(value, &registry), Ok(shop));
        }
    }

    #[test]
    fn wrong_type_is_an_error() {
        assert!(load(json!({ "range": "far" })).is_err());
        assert!(load(json!({ "color": 3 })).is_err());
    }
}
