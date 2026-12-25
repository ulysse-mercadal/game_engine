use crate::{FieldKind, FieldLook, WorldView};
use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use engine_api::ecs::Value;
use ui_kit::{tr, tr_with};

/// How far a number can be from a limit, for those that were rounded on their way.
const TOLERANCE: f64 = 1e-5;
/// How many choices a message lists.
const MOST_LISTED: usize = 20;

/// Refuses values that the user could not give: numbers out of the limits of their field or that
/// are not finite, and texts that are not one of the choices.
///
/// # Arguments
///
/// * `world` - Where the choices come from.
/// * `info` - The type of the value.
/// * `value` - What to check. Fields can be missing.
/// * `looks` - The limits and the choices of its fields.
///
/// # Errors
///
/// Fails with a text for the user.
pub fn check_values(
    world: WorldView,
    info: &'static TypeInfo,
    value: &Value,
    looks: &[FieldLook],
) -> Result<(), String> {
    let whole = Part {
        world,
        whole: value,
        name: "",
        look: None,
        looks,
    };
    whole.check(Some(info), value)
}

/// Finds what is missing in the items of lists, which have no usual value like the rest.
///
/// # Arguments
///
/// * `info` - The type of the value.
/// * `value` - What was given.
/// * `place` - Where the value is, for the text.
pub fn missing_field(info: &'static TypeInfo, value: &Value, place: &str) -> Option<String> {
    match (info, value) {
        (TypeInfo::Struct(info), Value::Object(fields)) => info.iter().find_map(|field| {
            let place = format!("{place}{}", field.name());
            let is_list = matches!(field.type_info(), Some(TypeInfo::List(_)));
            let place = if is_list { place } else { place + "." };
            missing_field(field.type_info()?, fields.get(field.name())?, &place)
        }),
        (TypeInfo::List(info), Value::Array(items)) => {
            let info = info.item_info()?;
            let mut items = items.iter().enumerate();
            items.find_map(|(index, item)| {
                let place = format!("{place}[{index}].");
                missing_in(info, item, &place).or_else(|| missing_field(info, item, &place))
            })
        }
        _ => None,
    }
}

/// The first field that an item of a list does not have.
///
/// # Arguments
///
/// * `info` - The type of the item.
/// * `item` - What was given.
/// * `place` - Where it is, for the text.
fn missing_in(info: &'static TypeInfo, item: &Value, place: &str) -> Option<String> {
    let (TypeInfo::Struct(info), Value::Object(given)) = (info, item) else {
        return None;
    };
    let mut fields = info.iter().map(NamedField::name);
    let missing = fields.find(|name| !given.contains_key(*name))?;
    let name = format!("{place}{missing}");
    Some(tr_with("`{name}` is missing", &[("name", &name)]))
}

/// What is known about a value inside another one.
#[derive(Clone, Copy)]
struct Part<'a> {
    world: WorldView<'a>,
    /// What the choices of a field can depend on.
    whole: &'a Value,
    /// The one of its field.
    name: &'a str,
    look: Option<&'a FieldLook>,
    /// Those of the fields inside.
    looks: &'a [FieldLook],
}

impl<'a> Part<'a> {
    /// Checks the value and those inside. Vectors are structures, but they are written as lists.
    ///
    /// # Arguments
    ///
    /// * `info` - Its type, if it is known.
    /// * `value` - What to check.
    fn check(&self, info: Option<&'static TypeInfo>, value: &'a Value) -> Result<(), String> {
        let Some(info) = info else {
            return Ok(());
        };
        match (info, value) {
            (TypeInfo::Struct(info), Value::Object(_)) => self.check_fields(info.iter(), value),
            (TypeInfo::Struct(info), Value::Array(items)) => {
                let types = info.iter().map(NamedField::type_info);
                self.check_items(types, items)
            }
            (TypeInfo::TupleStruct(info), _) => self.check_tuple(info.iter(), value),
            (TypeInfo::Tuple(info), _) => self.check_tuple(info.iter(), value),
            (TypeInfo::List(info), Value::Array(items)) => {
                self.check_items(items.iter().map(|_| info.item_info()), items)
            }
            (TypeInfo::Array(info), Value::Array(items)) => {
                self.check_items(items.iter().map(|_| info.item_info()), items)
            }
            (TypeInfo::Enum(info), _) => self.check_enum(info, value),
            (TypeInfo::Opaque(_), _) => match info.type_path() {
                "f32" => self.check_number(value, f64::from(f32::MAX)),
                "f64" => self.check_number(value, f64::MAX),
                _ if value.is_number() => self.check_number(value, f64::MAX),
                _ => self.check_text(value),
            },
            _ => Ok(()),
        }
    }

    /// Checks the fields that are given.
    ///
    /// # Arguments
    ///
    /// * `fields` - Those of the type.
    /// * `value` - The object that has them.
    fn check_fields(
        &self,
        mut fields: impl Iterator<Item = &'static NamedField>,
        value: &'a Value,
    ) -> Result<(), String> {
        fields.try_for_each(|field| {
            let name = field.name();
            let look = self.looks.iter().find(|look| look.name == name);
            let part = Part {
                world: self.world,
                whole: self.whole,
                name,
                look,
                looks: look.map_or(&[], |look| &look.fields),
            };
            let value = value.get(name);
            value.map_or(Ok(()), |value| part.check(field.type_info(), value))
        })
    }

    /// Checks a type whose fields have no name. A single one is written as the field itself.
    ///
    /// # Arguments
    ///
    /// * `fields` - Those of the type.
    /// * `value` - What to check.
    fn check_tuple(
        &self,
        fields: impl ExactSizeIterator<Item = &'static UnnamedField>,
        value: &'a Value,
    ) -> Result<(), String> {
        let is_alone = fields.len() == 1;
        let mut types = fields.map(UnnamedField::type_info);
        match value {
            _ if is_alone => self.check(types.next().flatten(), value),
            Value::Array(items) => self.check_items(types, items),
            _ => Ok(()),
        }
    }

    /// Checks several values that the user sees as one field.
    ///
    /// # Arguments
    ///
    /// * `types` - The type of each one.
    /// * `items` - The values.
    fn check_items(
        &self,
        types: impl Iterator<Item = Option<&'static TypeInfo>>,
        items: &'a [Value],
    ) -> Result<(), String> {
        let mut items = types.zip(items);
        items.try_for_each(|(info, item)| self.check(info, item))
    }

    /// Checks an option, or what a variant has.
    ///
    /// # Arguments
    ///
    /// * `info` - The type.
    /// * `value` - What to check.
    fn check_enum(&self, info: &'static EnumInfo, value: &'a Value) -> Result<(), String> {
        if info.type_path_table().module_path() == Some("core::option") {
            let some = info.variant("Some").filter(|_| !value.is_null());
            let Some(VariantInfo::Tuple(some)) = some else {
                return Ok(());
            };
            return self.check_tuple(some.iter(), value);
        }
        let mut variants = value.as_object().into_iter().flatten();
        variants.try_for_each(|(name, value)| match info.variant(name) {
            Some(VariantInfo::Struct(info)) => self.check_fields(info.iter(), value),
            Some(VariantInfo::Tuple(info)) => self.check_tuple(info.iter(), value),
            _ => Ok(()),
        })
    }

    /// Checks a number.
    ///
    /// # Arguments
    ///
    /// * `value` - The number, or the text that is written for one that is not finite.
    /// * `largest` - What its type can have.
    fn check_number(&self, value: &Value, largest: f64) -> Result<(), String> {
        let number = value.as_f64().filter(|number| number.abs() <= largest);
        let Some(number) = number else {
            let names: [(&str, &dyn std::fmt::Display); 1] = [("name", &self.name)];
            return Err(tr_with("`{name}` is not a finite number", &names));
        };
        let look = self.look;
        let Some([lowest, highest]) = look.and_then(|look| look.limits) else {
            return Ok(());
        };
        let is_angle = look.is_some_and(|look| look.kind == FieldKind::Angle);
        let shown = if is_angle {
            number.to_degrees()
        } else {
            number
        };
        let is_near = |limit: f64| {
            limit.is_finite() && (shown - limit).abs() <= TOLERANCE * limit.abs().max(1.0)
        };
        if (lowest..=highest).contains(&shown) || is_near(lowest) || is_near(highest) {
            return Ok(());
        }
        let values: [(&str, &dyn std::fmt::Display); 4] = [
            ("name", &self.name),
            ("value", &shown),
            ("lowest", &lowest),
            ("highest", &highest),
        ];
        let text = match highest.is_finite() {
            true => "`{name}` is {value}, not between {lowest} and {highest}",
            false => "`{name}` is {value}, less than {lowest}",
        };
        Err(tr_with(text, &values))
    }

    /// Checks a text that is one of a list.
    ///
    /// # Arguments
    ///
    /// * `value` - The text.
    fn check_text(&self, value: &Value) -> Result<(), String> {
        let choices = self.look.and_then(|look| look.choices);
        let Some((text, choices)) = value.as_str().zip(choices) else {
            return Ok(());
        };
        let choices = choices(self.world, self.whole);
        if text.is_empty() || choices.iter().any(|(choice, _)| choice == text) {
            return Ok(());
        }
        let listed = choices.iter().take(MOST_LISTED);
        let listed: Vec<_> = listed.map(|(choice, _)| choice.as_str()).collect();
        let listed = match listed.is_empty() {
            true => tr("none").to_owned(),
            false => listed.join(", "),
        };
        let values: [(&str, &dyn std::fmt::Display); 3] =
            [("name", &self.name), ("value", &text), ("choices", &listed)];
        let text = "`{name}` cannot be “{value}”. Choices: {choices}";
        Err(tr_with(text, &values))
    }
}
