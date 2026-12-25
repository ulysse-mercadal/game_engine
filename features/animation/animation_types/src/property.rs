//! Reads and writes the numbers of any component.

use bevy_reflect::{PartialReflect, ReflectMut, ReflectRef};
use glam::{EulerRot, Quat, Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

/// The numbers that a field is made of, each driven by its own curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Channels {
    pub kind: ValueKind,
    pub values: Vec<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    Number,
    /// Without decimals.
    Whole,
    /// 0 or 1.
    Toggle,
    /// X, Y, Z and W, or as many as there are.
    Vector,
    /// Angles around X, Y and Z, in radians, the same as in the properties.
    Rotation,
}

/// Every field that can be animated, by path.
///
/// # Arguments
///
/// * `component` - The component.
pub fn properties(component: &dyn PartialReflect) -> Vec<(String, Channels)> {
    let mut found = Vec::new();
    collect(component, String::new(), &mut found);
    found
}

/// The numbers of a field. `None` if there is no such field, or if it is not made of
/// numbers.
///
/// # Arguments
///
/// * `component` - The component.
/// * `path` - The path of the field.
pub fn read(component: &dyn PartialReflect, path: &str) -> Option<Channels> {
    let mut value = component;
    for name in names(path) {
        value = part(value, name)?;
    }
    channels(value)
}

/// Writes some numbers of a field, by channel. Returns whether that changed something.
///
/// # Arguments
///
/// * `component` - The component.
/// * `path` - The path of the field.
/// * `values` - The new numbers, with their channels. Those of a channel that is not there are ignored.
pub fn write(component: &mut dyn PartialReflect, path: &str, values: &[(u32, f32)]) -> bool {
    let mut value = component;
    for name in names(path) {
        match part_mut(value, name) {
            Some(inside) => value = inside,
            None => return false,
        }
    }
    let Some(old) = channels(value) else {
        return false;
    };
    let mut new = old.clone();
    for (channel, number) in values {
        if let Some(value) = new.values.get_mut(*channel as usize) {
            *value = *number;
        }
    }
    new != old && set(value, &new.values)
}

/// The same rotation, written with the angles that are the closest to those that are known. A
/// curve can then go around several times, and does not jump from a half turn to the opposite one.
///
/// # Arguments
///
/// * `angles` - The angles of the rotation around X, Y and Z, in radians.
/// * `known` - The angles to be close to, for those that are known.
pub fn nearest_angles(angles: [f32; 3], known: [Option<f32>; 3]) -> [f32; 3] {
    let near = |angles: [f32; 3]| {
        let turn = |angle: f32, goal: f32| angle + ((goal - angle) / TAU).round() * TAU;
        [0, 1, 2].map(|axis| turn(angles[axis], known[axis].unwrap_or(0.0)))
    };
    let distance = |angles: &[f32; 3]| {
        let axes = angles.iter().zip(known);
        let distances = axes.filter_map(|(angle, goal)| Some((angle - goal?).abs()));
        distances.sum::<f32>()
    };
    let [x, y, z] = angles;
    let (first, second) = (near(angles), near([PI - x, y + PI, z + PI]));
    match distance(&second) < distance(&first) {
        true => second,
        false => first,
    }
}

/// Of both ways to write a rotation, the one that turns the least around the axes that no curve
/// drives. They then stay the same while the others turn.
///
/// # Arguments
///
/// * `angles` - The angles of the rotation around X, Y and Z, in radians.
/// * `driven` - Whether a curve drives each axis.
pub fn simplest_angles(angles: [f32; 3], driven: [bool; 3]) -> [f32; 3] {
    let [x, y, z] = angles;
    let short = |angle: f32| angle - (angle / TAU).round() * TAU;
    let other = [PI - x, y + PI, z + PI].map(short);
    let turned = |angles: &[f32; 3]| {
        let axes = angles.iter().zip(driven);
        let free = axes.filter(|(_, is_driven)| !is_driven);
        free.map(|(angle, _)| angle.abs()).sum::<f32>()
    };
    match turned(&other) < turned(&angles) {
        true => other,
        false => angles,
    }
}

/// The names in the path of a field.
///
/// # Arguments
///
/// * `path` - The path.
fn names(path: &str) -> impl Iterator<Item = &str> {
    path.split('.').filter(|name| !name.is_empty())
}

/// Finds every field that can be animated in a value. Items of a list are left out:
/// they have no name that stays the same.
///
/// # Arguments
///
/// * `value` - The value.
/// * `path` - The path of the value itself.
/// * `found` - Where to add the fields.
fn collect(value: &dyn PartialReflect, path: String, found: &mut Vec<(String, Channels)>) {
    if let Some(channels) = channels(value) {
        return found.push((path, channels));
    }
    let mut add = |name: String, value: Option<&dyn PartialReflect>| {
        let path = match path.is_empty() {
            true => name,
            false => format!("{path}.{name}"),
        };
        if let Some(value) = value {
            collect(value, path, found);
        }
    };
    match value.reflect_ref() {
        ReflectRef::Struct(parts) => {
            for index in 0..parts.field_len() {
                let name = parts.name_at(index).unwrap_or_default().to_owned();
                add(name, parts.field_at(index));
            }
        }
        ReflectRef::TupleStruct(parts) => {
            (0..parts.field_len()).for_each(|index| add(index.to_string(), parts.field(index)));
        }
        ReflectRef::Enum(parts) => {
            for index in 0..parts.field_len() {
                let name = parts.name_at(index).map(str::to_owned);
                let name = name.unwrap_or_else(|| index.to_string());
                add(name, parts.field_at(index));
            }
        }
        _ => {}
    }
}

/// A field of a value, if it has it.
///
/// # Arguments
///
/// * `value` - The value.
/// * `name` - The name of the field, or its position.
fn part<'a>(value: &'a dyn PartialReflect, name: &str) -> Option<&'a dyn PartialReflect> {
    match value.reflect_ref() {
        ReflectRef::Struct(parts) => parts.field(name),
        ReflectRef::TupleStruct(parts) => parts.field(name.parse().ok()?),
        ReflectRef::Enum(parts) => match name.parse() {
            Ok(index) => parts.field_at(index),
            Err(_) => parts.field(name),
        },
        _ => None,
    }
}

/// A field of a value, if it has it, to change it.
///
/// # Arguments
///
/// * `value` - The value.
/// * `name` - The name of the field, or its position.
fn part_mut<'a>(
    value: &'a mut dyn PartialReflect,
    name: &str,
) -> Option<&'a mut dyn PartialReflect> {
    match value.reflect_mut() {
        ReflectMut::Struct(parts) => parts.field_mut(name),
        ReflectMut::TupleStruct(parts) => parts.field_mut(name.parse().ok()?),
        ReflectMut::Enum(parts) => match name.parse() {
            Ok(index) => parts.field_at_mut(index),
            Err(_) => parts.field_mut(name),
        },
        _ => None,
    }
}

/// Calls a macro with each type of number.
macro_rules! for_whole_numbers {
    ($call:ident) => {
        $call!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize)
    };
}

/// The numbers of a value. `None` for what is not made of numbers.
///
/// # Arguments
///
/// * `value` - The value.
fn channels(value: &dyn PartialReflect) -> Option<Channels> {
    let some = |kind, values: &[f32]| {
        let values = values.to_vec();
        Some(Channels { kind, values })
    };
    if let Some(value) = value.try_downcast_ref::<f32>() {
        return some(ValueKind::Number, &[*value]);
    }
    if let Some(value) = value.try_downcast_ref::<f64>() {
        return some(ValueKind::Number, &[*value as f32]);
    }
    if let Some(value) = value.try_downcast_ref::<bool>() {
        return some(ValueKind::Toggle, &[f32::from(*value)]);
    }
    if let Some(value) = value.try_downcast_ref::<Vec2>() {
        return some(ValueKind::Vector, &value.to_array());
    }
    if let Some(value) = value.try_downcast_ref::<Vec3>() {
        return some(ValueKind::Vector, &value.to_array());
    }
    if let Some(value) = value.try_downcast_ref::<Vec4>() {
        return some(ValueKind::Vector, &value.to_array());
    }
    if let Some(value) = value.try_downcast_ref::<Quat>() {
        let (y, x, z) = value.to_euler(EulerRot::YXZ);
        return some(ValueKind::Rotation, &[x, y, z]);
    }
    macro_rules! whole {
        ($($type:ty),*) => {
            $(if let Some(value) = value.try_downcast_ref::<$type>() {
                return some(ValueKind::Whole, &[*value as f32]);
            })*
        };
    }
    for_whole_numbers!(whole);
    None
}

/// Writes the numbers of a value, and returns whether that changed something, which is
/// always `true` for a rotation. Whole numbers are rounded, and stop at the limits of
/// their type. Except for a rotation, nothing is written if a number is NaN.
///
/// # Arguments
///
/// * `place` - The value.
/// * `values` - The new numbers, as many as [`channels`] gave.
fn set(place: &mut dyn PartialReflect, values: &[f32]) -> bool {
    match place.try_downcast_mut::<Quat>() {
        Some(rotation) => {
            *rotation = Quat::from_euler(EulerRot::YXZ, values[1], values[0], values[2]);
            return true;
        }
        None if values.iter().any(|value| value.is_nan()) => return false,
        None => {}
    }
    macro_rules! store {
        ($($type:ty: $value:expr),* $(,)?) => {
            $(if let Some(place) = place.try_downcast_mut::<$type>() {
                let value: $type = $value;
                let is_changed = *place != value;
                *place = value;
                return is_changed;
            })*
        };
    }
    store!(
        f32: values[0],
        f64: f64::from(values[0]),
        bool: values[0] >= 0.5,
        Vec2: Vec2::from_slice(values),
        Vec3: Vec3::from_slice(values),
        Vec4: Vec4::from_slice(values),
    );
    macro_rules! store_whole {
        ($($type:ty),*) => { store!($($type: values[0].round() as $type),*) };
    }
    for_whole_numbers!(store_whole);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_stay_close_to_those_that_are_known() {
        let degrees = |angles: [f32; 3]| angles.map(|it| it.to_degrees().round() as i32);
        let read = [60.0_f32, 180.0, 180.0].map(f32::to_radians);
        let x = |angle: f32| [Some(angle.to_radians()), None, None];
        assert_eq!(degrees(nearest_angles(read, x(120.0))), [120, 0, 0]);
        assert_eq!(degrees(nearest_angles(read, x(480.0))), [480, 0, 0]);
        assert_eq!(
            degrees(simplest_angles(read, [true, false, false])),
            [120, 0, 0]
        );
    }
}
