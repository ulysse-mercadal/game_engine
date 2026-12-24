//! Describes the values of components.

use bevy_reflect::TypeInfo;
use bevy_reflect::enums::{EnumInfo, VariantInfo};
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

/// Puts the fields of `new` in `old`, a value of the type `info`, and keeps the others. Fails
/// if there is a field that the type does not have, which would be forgotten.
pub fn merge(info: Option<&'static TypeInfo>, old: &mut Value, new: Value) -> Result<(), String> {
    match (info, new) {
        (Some(TypeInfo::Struct(info)), Value::Object(new)) => {
            if !old.is_object() {
                *old = Map::new().into();
            }
            for (name, value) in new {
                let field = info.field(&name).ok_or_else(|| {
                    let known = info.iter().map(|field| field.name()).collect::<Vec<_>>();
                    format!("there is no field `{name}`, only: {}", known.join(", "))
                })?;
                merge(field.type_info(), &mut old[&name], value)?;
            }
        }
        (Some(TypeInfo::List(info)), Value::Array(new)) => {
            let items = new.into_iter().map(|item| whole(info.item_info(), item));
            *old = items.collect::<Result<_, _>>()?;
        }
        (Some(TypeInfo::Enum(info)), new) if !new.is_null() => match some_type(info) {
            Some(some) => merge(Some(some), old, new)?,
            None => *old = new,
        },
        (_, new) => *old = new,
    }
    Ok(())
}

/// A value that replaces another, once its fields are checked.
pub fn whole(info: Option<&'static TypeInfo>, new: Value) -> Result<Value, String> {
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
        Flat { size: f32 },
    }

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
        ] {
            let error = whole(info, wrong).unwrap_err();
            assert!(error.contains("there is no field"), "{error}");
        }
    }
}
