//! Describes the values of components.

use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use editor_api::{ComponentLook, FieldKind, FieldLook, WorldView};
use engine_api::ecs::{ComponentDescriptor, Value, catch_panic};
use serde_json::{Map, json};

/// Types inside types, further than any that an AI changes.
const MAX_DEPTH: usize = 6;
/// How many texts are listed for a field that is one of them.
const MOST_CHOICES: usize = 50;

/// What a component holds at first, and what its fields can be.
///
/// # Arguments
///
/// * `component` - The component.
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

/// The settings of an action by name, or by path for those inside others: what each one is for, its
/// type, its usual value, its unit and its limits.
///
/// # Arguments
///
/// * `world` - Where the choices come from.
/// * `settings` - Their type.
/// * `look` - How the user sees them, if it is known.
pub fn describe_settings(
    world: WorldView,
    settings: &ComponentDescriptor,
    look: Option<&ComponentLook>,
) -> Value {
    let info = (settings.type_info)();
    let default = (settings.default_value)().unwrap_or_default();
    let mut fields = Map::new();
    let looks = look.map_or(&[][..], |look| &look.fields);
    let source = Source {
        world,
        whole: &default,
    };
    add_fields(source, info, looks, &default, "", MAX_DEPTH, &mut fields);
    let mut choices = Map::new();
    find_choices(info, "", MAX_DEPTH, &mut choices);
    for (path, choices) in choices {
        let path = path.trim_end_matches(".?").trim_end_matches(".[]");
        if let Some(field) = fields.get_mut(path) {
            field["choices"] = choices;
        }
    }
    fields.into()
}

/// What the choices of a field come from.
#[derive(Clone, Copy)]
struct Source<'a> {
    world: WorldView<'a>,
    /// All the settings, with their usual values.
    whole: &'a Value,
}

/// Describes the fields of a type, and those of the types inside.
///
/// # Arguments
///
/// * `source` - Where the choices come from.
/// * `info` - The type.
/// * `looks` - How the user sees its fields.
/// * `default` - Its usual value.
/// * `path` - Where it is, empty for the settings themselves.
/// * `depth` - How many types inside types can still be described.
/// * `described` - Where to add them, by path.
fn add_fields(
    source: Source,
    info: &'static TypeInfo,
    looks: &[FieldLook],
    default: &Value,
    path: &str,
    depth: usize,
    described: &mut Map<String, Value>,
) {
    let (TypeInfo::Struct(info), Some(depth)) = (info, depth.checked_sub(1)) else {
        return;
    };
    for field in info.iter() {
        let name = field.name();
        let look = looks.iter().find(|look| look.name == name);
        let default = &default[name];
        let path = match path {
            "" => name.to_owned(),
            path => format!("{path}.{name}"),
        };
        described.insert(path.clone(), describe_field(source, field, look, default));
        let is_vector = field.type_path_table().module_path() == Some("glam");
        if let Some(inside) = field.type_info().filter(|_| !is_vector) {
            let looks = look.map_or(&[][..], |look| &look.fields);
            add_fields(source, inside, looks, default, &path, depth, described);
        }
    }
}

/// Describes a single field.
///
/// The user reads degrees, but an AI gives radians.
///
/// # Arguments
///
/// * `source` - Where the choices come from.
/// * `field` - The field.
/// * `look` - How the user sees it.
/// * `default` - Its usual value.
fn describe_field(
    source: Source,
    field: &NamedField,
    look: Option<&FieldLook>,
    default: &Value,
) -> Value {
    let kind = field.type_path_table().short_path();
    let mut description = json!({
        "type": kind.replace("Entity", "object id"),
        "default": default,
    });
    if let Some(docs) = field.docs() {
        description["about"] = plain(docs).into();
    }
    let Some(look) = look else {
        return description;
    };
    let is_angle = look.kind == FieldKind::Angle;
    let unit = if is_angle { "radians" } else { look.unit };
    if !unit.is_empty() {
        description["unit"] = unit.into();
    }
    if let Some(limits) = look.limits {
        let limits = limits.map(|limit| if is_angle { limit.to_radians() } else { limit });
        let [lowest, highest] = limits.map(|limit| limit.is_finite().then_some(limit));
        description["limits"] = json!([lowest, highest]);
    }
    if let Some(choices) = look.choices {
        let choices = catch_panic(|| choices(source.world, source.whole)).unwrap_or_default();
        let choices = choices.into_iter().map(|(choice, _)| choice);
        description["choices"] = choices.take(MOST_CHOICES).collect();
    }
    let holds = match look.kind {
        FieldKind::Color => "red, green and blue, linear".to_owned(),
        FieldKind::Layer => "the name of a layer".to_owned(),
        FieldKind::File(kind) => format!("the path of a file from the assets, `{kind}`"),
        FieldKind::Plain | FieldKind::Angle | FieldKind::Scale => String::new(),
    };
    if !holds.is_empty() {
        description["holds"] = holds.into();
    }
    description
}

/// The documentation of something in the code, on one line and without its links.
///
/// # Arguments
///
/// * `docs` - As it is in the code.
pub fn plain(docs: &str) -> String {
    let words = docs.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = String::new();
    let mut left = &*words;
    while let Some(start) = left.find("](") {
        text += &left[..start];
        let link = &left[start..];
        left = link.find(')').map_or("", |end| &link[end + 1..]);
    }
    text += left;
    text.replace(['[', ']'], "")
}

/// Refuses settings that a type does not have. The type of each value is not checked.
///
/// # Arguments
///
/// * `settings` - The type.
/// * `given` - What to check. Fields can be missing.
///
/// # Errors
///
/// Fails if the settings are not an object, or if one of them does not exist.
pub fn check_settings(settings: &ComponentDescriptor, given: &Value) -> Result<(), String> {
    if !given.is_object() {
        return Err("the settings are an object with their names".to_owned());
    }
    let mut value = (settings.default_value)().unwrap_or_default();
    merge(Some((settings.type_info)()), &mut value, given.clone())
}

/// Lists the variants of every enum, by the path of its field.
///
/// # Arguments
///
/// * `info` - The type to look in.
/// * `path` - The path of the field that has this type.
/// * `depth` - How many types can still be inside each other. It stops the types that
///   contain themselves.
/// * `choices` - What gets the variants.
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

/// Whether an enum is `Option`.
///
/// # Arguments
///
/// * `info` - The type.
fn is_option(info: &EnumInfo) -> bool {
    info.type_path_table().module_path() == Some("core::option")
}

/// The type inside an option. `None` for any other type.
///
/// # Arguments
///
/// * `info` - The type.
pub fn inside_option(info: &'static TypeInfo) -> Option<&'static TypeInfo> {
    match info {
        TypeInfo::Enum(info) => some_type(info),
        _ => None,
    }
}

/// What an option holds when it is not empty. It is written without the option.
///
/// # Arguments
///
/// * `info` - The type of the option.
fn some_type(info: &'static EnumInfo) -> Option<&'static TypeInfo> {
    match info.variant("Some").filter(|_| is_option(info))? {
        VariantInfo::Tuple(some) => some.field_at(0)?.type_info(),
        _ => None,
    }
}

/// How a variant is written: a name, or an object with the name and what is inside.
///
/// # Arguments
///
/// * `info` - The variant.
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

/// The name of a type, where a value would be.
///
/// # Arguments
///
/// * `kind` - The type.
fn short(kind: &str) -> Value {
    format!("<{kind}>").into()
}

/// Puts the fields that an AI gives in a value, and keeps the others. Lists and maps
/// are replaced.
///
/// # Arguments
///
/// * `info` - The type of the value. `None` if it is unknown.
/// * `old` - The value, which gets the new one.
/// * `new` - What the AI gives.
///
/// # Errors
///
/// Fails if there is a field that the type does not have, which would be forgotten.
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

/// Puts a value in place of another. It never fails, and only looks like the other ways
/// to change a value.
///
/// # Arguments
///
/// * `old` - The value, which gets the new one.
/// * `new` - What the AI gives.
fn replace(old: &mut Value, new: Value) -> Result<(), String> {
    *old = new;
    Ok(())
}

/// Changes some fields of a struct.
///
/// Types that have their own way of being saved can give other names, which are kept.
///
/// # Arguments
///
/// * `fields` - The fields that the type has.
/// * `old` - The value, which gets the new one.
/// * `new` - What the AI gives.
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

/// Changes the fields of a tuple, which are all given. A single field is written as the
/// field itself.
///
/// # Arguments
///
/// * `fields` - The fields that the type has.
/// * `old` - The value, which gets the new one.
/// * `new` - What the AI gives.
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
///
/// # Arguments
///
/// * `info` - The type of the enum.
/// * `old` - The value, which gets the new one.
/// * `new` - What the AI gives.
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
///
/// # Arguments
///
/// * `info` - Its type. `None` if it is unknown.
/// * `new` - What the AI gives.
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
