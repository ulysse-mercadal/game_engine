//! Describes the values of components.

use bevy_reflect::TypeInfo;
use bevy_reflect::enums::VariantInfo;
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
        TypeInfo::Enum(info) if is_option(info.type_path_table().module_path()) => {
            let some = info.variant("Some");
            if let Some(VariantInfo::Tuple(some)) = some {
                go_on(some.field_at(0).and_then(|field| field.type_info()), "?");
            }
        }
        TypeInfo::Enum(info) => {
            let variants = info.iter().map(variant).collect();
            choices.insert(path.to_owned(), variants);
        }
        _ => {}
    }
}

fn is_option(module: Option<&str>) -> bool {
    module == Some("core::option")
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

/// Puts the fields of `new` in `old`, and keeps the others.
pub fn merge(old: &mut Value, new: Value) {
    match (old, new) {
        // The variant of an enum is replaced, not mixed with another.
        (Value::Object(old), Value::Object(new)) if new.keys().all(|it| old.contains_key(it)) => {
            for (name, value) in new {
                match old.get_mut(&name) {
                    Some(old) => merge(old, value),
                    None => _ = old.insert(name, value),
                }
            }
        }
        (old, new) => *old = new,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fields_that_are_given_change() {
        let mut value = json!({ "place": { "x": 1, "y": 2 }, "kind": { "Round": 1 }, "list": [1] });
        let new = json!({ "place": { "y": 3 }, "kind": { "Flat": 2 }, "list": [] });
        merge(&mut value, new);
        let expected = json!({
            "place": { "x": 1, "y": 3 }, "kind": { "Flat": 2 }, "list": [],
        });
        assert_eq!(value, expected);
    }
}
