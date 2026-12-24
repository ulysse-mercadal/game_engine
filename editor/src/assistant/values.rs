//! Describes the values of components.

use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use engine_api::ecs::{ComponentDescriptor, Value};
use serde_json::{Map, json};

/// Types inside types, further than any that an AI changes.
const MAX_DEPTH: usize = 6;

/// What a component holds at first, and what its fields can be.
pub fn describe(component: &ComponentDescriptor) -> Value {
    let mut choices = Map::new();
    find_choices((component.type_info)(), "", MAX_DEPTH, &mut choices);
    let mut description = json!({ "id": component.id });
    match (component.default_value)() {
        Ok(value) => description["default"] = value,
        Err(why) => description["needs a value"] = why.into(),
    }
    if component.is_relation() {
        description["links to"] = "another object, by its id".into();
    }
    if !choices.is_empty() {
        description["choices"] = choices.into();
    }
    description
}

/// Lists the variants of every enum, by the path of its field.
fn find_choices(
    info: &'static TypeInfo,
    path: &str,
    depth: usize,
    choices: &mut Map<String, Value>,
) {
    let Some(depth) = depth.checked_sub(1) else {
        return;
    };
    let mut go_on = |info: Option<&'static TypeInfo>, name: &str| {
        if let Some(info) = info {
            let path = match path {
                "" => name.to_owned(),
                path => format!("{path}.{name}"),
            };
            find_choices(info, &path, depth, choices);
        }
    };
    match info {
        TypeInfo::Struct(info) => {
            for field in info.iter() {
                go_on(field.type_info(), field.name());
            }
        }
        TypeInfo::TupleStruct(info) => {
            for field in info.iter() {
                go_on(field.type_info(), &field.index().to_string());
            }
        }
        TypeInfo::List(info) => go_on(info.item_info(), "[]"),
        TypeInfo::Array(info) => go_on(info.item_info(), "[]"),
        TypeInfo::Enum(info) if is_option(info) => go_on(some_type(info), "?"),
        TypeInfo::Enum(info) => {
            let variants = info.iter().map(variant).collect();
            choices.insert(path.to_owned(), variants);
        }
        _ => {}
    }
}

fn is_option(info: &EnumInfo) -> bool {
    info.type_path_table().module_path() == Some("core::option")
}

/// What an option holds when it is not empty. It is written without the option.
fn some_type(info: &'static EnumInfo) -> Option<&'static TypeInfo> {
    match info.variant("Some").filter(|_| is_option(info))? {
        VariantInfo::Tuple(some) => some.field_at(0)?.type_info(),
        _ => None,
    }
}

/// As it is written: a name, or an object with the name and what is inside.
fn variant(info: &VariantInfo) -> Value {
    match info {
        VariantInfo::Unit(info) => info.name().into(),
        VariantInfo::Tuple(info) => {
            let types = info
                .iter()
                .map(|field| short(field.type_path_table().short_path()));
            match &*types.collect::<Vec<_>>() {
                [alone] => json!({ info.name(): alone }),
                types => json!({ info.name(): types }),
            }
        }
        VariantInfo::Struct(info) => {
            let fields = info.iter().map(|field| {
                let kind = field.type_path_table().short_path();
                (field.name().to_owned(), short(kind))
            });
            json!({ info.name(): fields.collect::<Map<_, _>>() })
        }
    }
}

fn short(kind: &str) -> Value {
    format!("<{kind}>").into()
}

/// Puts the fields of `new` in `old`, a value of the type `info`, and keeps the others. Lists
/// and maps are replaced. Fails if there is a field that the type does not have, which would be
/// forgotten.
pub fn merge(info: Option<&'static TypeInfo>, old: &mut Value, new: Value) -> Result<(), String> {
    match (info, new) {
        (Some(TypeInfo::Struct(info)), Value::Object(new)) => {
            merge_fields(&info.iter().collect::<Vec<_>>(), old, new)
        }
        (Some(TypeInfo::TupleStruct(info)), new) => {
            merge_tuple(&info.iter().collect::<Vec<_>>(), old, new)
        }
        (Some(TypeInfo::Tuple(info)), new) => {
            merge_tuple(&info.iter().collect::<Vec<_>>(), old, new)
        }
        (Some(TypeInfo::List(info)), Value::Array(new)) => {
            let items = new.into_iter().map(|item| whole(info.item_info(), item));
            replace(old, items.collect::<Result<_, _>>()?)
        }
        (Some(TypeInfo::Array(info)), Value::Array(new)) => {
            let items = new.into_iter().map(|item| whole(info.item_info(), item));
            replace(old, items.collect::<Result<_, _>>()?)
        }
        (Some(TypeInfo::Map(info)), Value::Object(new)) => {
            let entries = new
                .into_iter()
                .map(|(key, value)| Ok((key, whole(info.value_info(), value)?)));
            replace(old, Value::Object(entries.collect::<Result<_, String>>()?))
        }
        (Some(TypeInfo::Enum(info)), new) if !new.is_null() => match some_type(info) {
            Some(some) => merge(Some(some), old, new),
            None => merge_variant(info, old, new),
        },
        (_, new) => replace(old, new),
    }
}

fn replace(old: &mut Value, new: Value) -> Result<(), String> {
    *old = new;
    Ok(())
}

fn merge_fields(
    fields: &[&'static NamedField],
    old: &mut Value,
    new: Map<String, Value>,
) -> Result<(), String> {
    if !old.is_object() {
        *old = Map::new().into();
    }
    for (name, value) in new {
        let field = fields.iter().find(|field| field.name() == name);
        // Types that have their own way of being saved can give other names.
        if field.is_none() && old.get(&name).is_none() {
            let known = fields.iter().map(|field| field.name()).collect::<Vec<_>>();
            let known = known.join(", ");
            return Err(format!("there is no field `{name}`, only: {known}"));
        }
        let info = field.and_then(|field| field.type_info());
        merge(info, &mut old[&name], value)?;
    }
    Ok(())
}

/// A single field is written as the field itself.
fn merge_tuple(
    fields: &[&'static UnnamedField],
    old: &mut Value,
    new: Value,
) -> Result<(), String> {
    match (fields, new) {
        ([alone], new) => merge(alone.type_info(), old, new),
        (_, Value::Array(new)) if new.len() == fields.len() => {
            let items = fields.iter().zip(new);
            let items = items.map(|(field, item)| whole(field.type_info(), item));
            replace(old, items.collect::<Result<_, _>>()?)
        }
        (_, new) => replace(old, new),
    }
}

/// See [`variant`] for how it is written. The fields are kept if the variant is the same.
fn merge_variant(info: &'static EnumInfo, old: &mut Value, new: Value) -> Result<(), String> {
    let Value::Object(new) = new else {
        return replace(old, new);
    };
    let mut merged = Map::new();
    for (name, new) in new {
        let mut value = old.get_mut(&name).map(Value::take).unwrap_or_default();
        match (info.variant(&name), new) {
            (Some(VariantInfo::Struct(info)), Value::Object(new)) => {
                merge_fields(&info.iter().collect::<Vec<_>>(), &mut value, new)?;
            }
            (Some(VariantInfo::Tuple(info)), new) => {
                merge_tuple(&info.iter().collect::<Vec<_>>(), &mut value, new)?;
            }
            (_, new) => value = new,
        }
        merged.insert(name, value);
    }
    replace(old, merged.into())
}

/// A value that replaces another, once its fields are checked.
fn whole(info: Option<&'static TypeInfo>, new: Value) -> Result<Value, String> {
    let mut value = Value::Null;
    merge(info, &mut value, new)?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_reflect::{Reflect, Typed};

    #[derive(Reflect)]
    struct Lamp {
        place: Place,
        kind: Kind,
        parts: Vec<Place>,
        spare: Option<Place>,
    }

    #[derive(Reflect)]
    struct Place {
        x: f32,
        y: f32,
    }

    #[derive(Reflect)]
    enum Kind {
        Round(f32),
        Flat { size: f32, turn: f32 },
    }

    #[derive(Reflect)]
    struct Shell(Place);

    #[test]
    fn only_the_fields_that_are_given_change() {
        let info = Some(Lamp::type_info());
        let place = json!({ "x": 1, "y": 2 });
        let mut value = json!({
            "place": place, "kind": { "Round": 1 }, "parts": [place], "spare": null,
        });
        let new = json!({
            "place": { "y": 3 }, "kind": { "Flat": { "size": 2 } }, "parts": [], "spare": place,
        });
        merge(info, &mut value, new).unwrap();
        let expected = json!({
            "place": { "x": 1, "y": 3 }, "kind": { "Flat": { "size": 2 } }, "parts": [],
            "spare": place,
        });
        assert_eq!(value, expected);
    }

    #[test]
    fn a_field_that_does_not_exist_is_told() {
        let info = Some(Lamp::type_info());
        for wrong in [
            json!({ "position": [1, 2] }),
            json!({ "place": { "z": 1 } }),
            json!({ "parts": [{ "z": 1 }] }),
            json!({ "spare": { "z": 1 } }),
            json!({ "kind": { "Flat": { "z": 1 } } }),
        ] {
            let error = whole(info, wrong).unwrap_err();
            assert!(error.contains("there is no field"), "{error}");
        }
    }

    #[test]
    fn a_variant_and_a_shell_keep_their_other_fields() {
        let mut kind = json!({ "Flat": { "size": 1, "turn": 2 } });
        let new = json!({ "Flat": { "size": 3 } });
        merge(Some(Kind::type_info()), &mut kind, new).unwrap();
        assert_eq!(kind, json!({ "Flat": { "size": 3, "turn": 2 } }));
        let mut shell = json!({ "x": 1, "y": 2 });
        merge(Some(Shell::type_info()), &mut shell, json!({ "x": 3 })).unwrap();
        assert_eq!(shell, json!({ "x": 3, "y": 2 }));
        assert!(whole(Some(Shell::type_info()), json!({ "z": 3 })).is_err());
    }

    #[test]
    fn a_field_can_have_another_name_when_it_is_saved() {
        let mut place = json!({ "acrossX": 1, "y": 2 });
        merge(
            Some(Place::type_info()),
            &mut place,
            json!({ "acrossX": 3 }),
        )
        .unwrap();
        assert_eq!(place, json!({ "acrossX": 3, "y": 2 }));
    }
}
