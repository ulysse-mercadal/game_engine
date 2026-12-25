//! Leaves room in default values for shorter saved lists.

use bevy_reflect::enums::Enum;
use bevy_reflect::{PartialReflect, ReflectMut, ReflectRef};

/// Takes out of each list of a default value what the saved one does not have. Applying a value
/// only changes or adds items.
///
/// # Arguments
///
/// * `value` - The default value. It is changed.
/// * `saved` - What will be applied to it.
pub fn shorten_lists(value: &mut dyn PartialReflect, saved: &dyn PartialReflect) {
    match (value.reflect_mut(), saved.reflect_ref()) {
        (ReflectMut::List(list), ReflectRef::List(saved)) => {
            while list.len() > saved.len() {
                list.pop();
            }
            for (index, saved) in saved.iter().enumerate() {
                shorten_inside(list.get_mut(index), Some(saved));
            }
        }
        (ReflectMut::Array(array), ReflectRef::Array(saved)) => {
            for (index, saved) in saved.iter().enumerate() {
                shorten_inside(array.get_mut(index), Some(saved));
            }
        }
        (ReflectMut::Struct(fields), ReflectRef::Struct(saved)) => {
            for index in 0..fields.field_len() {
                let saved = fields.name_at(index).and_then(|name| saved.field(name));
                shorten_inside(fields.field_at_mut(index), saved);
            }
        }
        (ReflectMut::TupleStruct(fields), ReflectRef::TupleStruct(saved)) => {
            for (index, saved) in saved.iter_fields().enumerate() {
                shorten_inside(fields.field_mut(index), Some(saved));
            }
        }
        (ReflectMut::Tuple(fields), ReflectRef::Tuple(saved)) => {
            for (index, saved) in saved.iter_fields().enumerate() {
                shorten_inside(fields.field_mut(index), Some(saved));
            }
        }
        (ReflectMut::Map(map), ReflectRef::Map(saved)) => {
            for (key, saved) in saved.iter() {
                shorten_inside(map.get_mut(key), Some(saved));
            }
        }
        (ReflectMut::Enum(fields), ReflectRef::Enum(saved))
            if fields.variant_name() == saved.variant_name() =>
        {
            shorten_variant(fields, saved);
        }
        _ => {}
    }
}

/// The same for the fields of a variant.
///
/// # Arguments
///
/// * `fields` - The default value. It is changed.
/// * `saved` - The same variant, as it was saved.
fn shorten_variant(fields: &mut dyn Enum, saved: &dyn Enum) {
    for index in 0..fields.field_len() {
        let name = fields.name_at(index).map(str::to_owned);
        let saved = match name {
            Some(name) => saved.field(&name),
            None => saved.field_at(index),
        };
        shorten_inside(fields.field_at_mut(index), saved);
    }
}

/// The same for a part of a value, if both have it.
///
/// # Arguments
///
/// * `value` - The part of the default value. It is changed.
/// * `saved` - What will be applied to it.
fn shorten_inside(value: Option<&mut dyn PartialReflect>, saved: Option<&dyn PartialReflect>) {
    if let (Some(value), Some(saved)) = (value, saved) {
        shorten_lists(value, saved);
    }
}
