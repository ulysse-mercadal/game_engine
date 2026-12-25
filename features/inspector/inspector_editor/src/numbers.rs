use crate::fields::{Change, Edit};
use editor_api::egui::Ui;
use editor_api::ui_kit::{Edited, Number as Control, color, color_code, number, vector};
use editor_api::{FieldKind, FieldLook};
use engine_api::ecs::Value;
use glam::{EulerRot, Quat};
use serde_json::Number;

/// Edits a number of the Rust type `kind`. Whole numbers stay in the range of the type.
pub fn edit(
    ui: &mut Ui,
    name: &str,
    value: &mut Number,
    is_mixed: bool,
    kind: &str,
    look: Option<&FieldLook>,
) -> Option<Edit> {
    let scale = scale(look);
    let shown = value.as_f64()? * scale;
    let shown = (!is_mixed).then_some(shown);
    let edited = number(ui, name, shown, &control(value, kind, look))?;
    let new = to_number(edited.value / scale, value, kind)?;
    // A whole number may be the same once it is rounded.
    let has_changed = is_mixed || new != *value;
    *value = new;
    has_changed.then(|| edit_of(edited))
}

/// What an option of the type `kind` gets when it is turned on, if its look tells it.
pub fn start(look: &FieldLook, kind: &str) -> Option<Value> {
    let start = look.start? / scale(Some(look));
    to_number(start, &Number::from(0), kind).map(Value::Number)
}

/// Edits numbers that go together. `is_mixed` tells which ones stand for several values.
pub fn edit_vector(
    ui: &mut Ui,
    name: &str,
    items: &mut [Value],
    is_mixed: impl Fn(usize) -> bool,
    kind: &str,
    look: Option<&FieldLook>,
) -> Option<Edit> {
    let scale = scale(look);
    let first = items.first()?.as_number()?.clone();
    let value = |item: &Value| item.as_f64().unwrap_or_default() * scale;
    let values = items.iter().map(value).enumerate();
    let values = values.map(|(index, value)| (!is_mixed(index)).then_some(value));
    let values: Vec<_> = values.collect();
    let (index, edited) = vector(ui, name, &values, &control(&first, kind, look))?;
    let new = to_number(edited.value / scale, &first, kind)?.into();
    let has_changed = is_mixed(index) || new != items[index];
    items[index] = new;
    has_changed.then(|| edit_of(edited).inside(&index.to_string()))
}

/// Edits a quaternion as angles in degrees.
pub fn edit_rotation(
    ui: &mut Ui,
    name: &str,
    items: &mut [Value],
    is_mixed: bool,
    step: Option<f64>,
) -> Option<Edit> {
    let rotation = rotation(items)?;
    // Several angles give the same rotation. Those that the user chose are kept for as
    // long as the rotation is the one they gave.
    let id = ui.scope_id().with("angles");
    let chosen = ui.data(|data| data.get_temp::<[f32; 3]>(id));
    let is_current = |angles: &[f32; 3]| from_angles(*angles).abs_diff_eq(rotation, 1e-4);
    let mut angles = chosen
        .filter(is_current)
        .unwrap_or_else(|| to_angles(rotation));
    let control = Control {
        unit: "°",
        decimals: 1,
        speed: 0.5,
        step,
        ..Control::default()
    };
    let shown = angles.map(|angle| (!is_mixed).then_some(f64::from(angle)));
    let (index, edited) = vector(ui, name, &shown, &control)?;
    angles[index] = Some(edited.value as f32).filter(|angle| angle.is_finite())?;
    ui.data_mut(|data| data.insert_temp(id, angles));
    items.clone_from_slice(&saved(from_angles(angles)));
    let angle = Angle {
        axis: index,
        degrees: angles[index],
    };
    Some(Edit {
        change: Change::Angle(angle),
        ..edit_of(edited)
    })
}

/// One of the angles of a rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Angle {
    axis: usize,
    degrees: f32,
}

impl Angle {
    /// Gives it to a saved rotation, whose other angles stay the same.
    pub fn set(self, value: &mut Value) {
        let items = value.as_array_mut();
        let Some((items, rotation)) = items.and_then(|it| rotation(it).map(|old| (it, old))) else {
            return;
        };
        let mut angles = to_angles(rotation);
        angles[self.axis] = self.degrees;
        items.clone_from_slice(&saved(from_angles(angles)));
    }
}

fn rotation(items: &[Value]) -> Option<Quat> {
    let parts: Vec<_> = items.iter().filter_map(Value::as_f64).collect();
    let [x, y, z, w] = parts[..] else {
        return None;
    };
    Some(Quat::from_xyzw(x as f32, y as f32, z as f32, w as f32))
}

fn saved(rotation: Quat) -> [Value; 4] {
    rotation.to_array().map(|part| f64::from(part).into())
}

/// Edits a linear color as the screen shows it. What is brighter than the screen can
/// show stays as it is until another color is chosen.
pub fn edit_color(ui: &mut Ui, name: &str, items: &mut [Value], is_mixed: bool) -> Option<Edit> {
    let parts: Vec<_> = items.iter().filter_map(Value::as_f64).collect();
    let linear: [f64; 3] = parts.try_into().ok()?;
    let shown = (!is_mixed).then(|| linear.map(to_screen));
    let edited = color(ui, name, shown)?;
    let changed = edited
        .value
        .map(|part| f64::from(from_screen(part) as f32).into());
    items.clone_from_slice(&changed);
    Some(edit_of(edited))
}

/// The sRGB curve.
fn to_screen(linear: f64) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let curved = match linear <= 0.003_130_8 {
        true => linear * 12.92,
        false => 1.055 * linear.powf(1.0 / 2.4) - 0.055,
    };
    (curved * 255.0).round() as u8
}

fn from_screen(shown: u8) -> f64 {
    let shown = f64::from(shown) / 255.0;
    match shown <= 0.040_45 {
        true => shown / 12.92,
        false => ((shown + 0.055) / 1.055).powf(2.4),
    }
}

/// A number as its field shows it, for a summary.
///
/// # Arguments
///
/// * `value` - What is saved.
/// * `kind` - Its Rust type.
/// * `look` - The one of its field.
pub fn number_text(value: &Number, kind: &str, look: Option<&FieldLook>) -> String {
    let shown = value.as_f64().unwrap_or_default() * scale(look);
    let Control { unit, decimals, .. } = control(value, kind, look);
    let space = if matches!(unit, "" | "°") { "" } else { " " };
    format!("{shown:.decimals$}{space}{unit}")
}

/// A linear color as its field shows it, for a summary.
///
/// # Arguments
///
/// * `items` - Red, green and blue.
pub fn color_text(items: &[Value]) -> String {
    let parts = items.iter().filter_map(Value::as_f64).map(to_screen);
    let parts: Vec<_> = parts.collect();
    parts.try_into().map(color_code).unwrap_or_default()
}

/// From what is saved to what the user sees.
fn scale(look: Option<&FieldLook>) -> f64 {
    match look.map(|look| look.kind) {
        Some(FieldKind::Angle) => 180.0 / std::f64::consts::PI,
        _ => 1.0,
    }
}

fn control(value: &Number, kind: &str, look: Option<&FieldLook>) -> Control {
    let size = value.as_f64().unwrap_or_default().abs() * scale(look);
    let mut control = match limits(kind, value) {
        Some([low, high]) => Control {
            decimals: 0,
            speed: 0.2,
            range: low..=high,
            ..Control::default()
        },
        // Large numbers change faster.
        None => Control {
            speed: size.max(1.0) * 0.01,
            ..Control::default()
        },
    };
    if let Some(look) = look {
        control.unit = look.unit;
        control.decimals = look.decimals.unwrap_or(control.decimals);
        if let Some([low, high]) = look.limits {
            control.range = low..=high;
            // Without an end, there is nothing to fill.
            if high.is_finite() {
                control.has_gauge = true;
                control.speed = (high - low) / 400.0;
            }
        }
    }
    control
}

/// Of a type of whole numbers. If the type is unknown, the value tells what it is.
fn limits(kind: &str, value: &Number) -> Option<[f64; 2]> {
    macro_rules! limits {
        ($type:ty) => {
            Some([<$type>::MIN as f64, <$type>::MAX as f64])
        };
    }
    match kind {
        "u8" => limits!(u8),
        "u16" => limits!(u16),
        "u32" => limits!(u32),
        "u64" | "usize" => limits!(u64),
        "i8" => limits!(i8),
        "i16" => limits!(i16),
        "i32" => limits!(i32),
        "i64" | "isize" => limits!(i64),
        "f32" | "f64" => None,
        _ if !value.is_f64() => limits!(i64),
        _ => None,
    }
}

/// `None` for what cannot be saved as a number.
fn to_number(edited: f64, old: &Number, kind: &str) -> Option<Number> {
    match limits(kind, old) {
        // These conversions stop at the limits of the type.
        Some([0.0, _]) => Some((edited.round() as u64).into()),
        Some(_) => Some((edited.round() as i64).into()),
        None if kind == "f32" => Number::from_f64(f64::from(edited as f32)),
        None => Number::from_f64(edited),
    }
}

/// Around X, Y and Z, in degrees.
fn to_angles(rotation: Quat) -> [f32; 3] {
    let (y, x, z) = rotation.to_euler(EulerRot::YXZ);
    // Without the noise of the conversion, which could show as "-0.0".
    [x, y, z].map(|angle| (angle.to_degrees() * 1e3).round() / 1e3 + 0.0)
}

fn from_angles(angles: [f32; 3]) -> Quat {
    let [x, y, z] = angles.map(f32::to_radians);
    Quat::from_euler(EulerRot::YXZ, y, x, z)
}

fn edit_of<T>(edited: Edited<T>) -> Edit {
    Edit {
        gesture: edited.gesture,
        ..Edit::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_keeps_its_code() {
        for part in 0..=255 {
            assert_eq!(to_screen(from_screen(part)), part);
        }
        assert_eq!(to_screen(4.0), 255);
    }

    #[test]
    fn whole_numbers_stay_in_their_type() {
        let old = Number::from(3);
        let written = |value, kind| to_number(value, &old, kind).unwrap().to_string();
        assert_eq!(written(12.6, "u8"), "13");
        assert_eq!(written(-4.0, "i32"), "-4");
        assert_eq!(written(f64::MAX, "u64"), u64::MAX.to_string());
        assert!(to_number(f64::INFINITY, &old, "f32").is_none());
    }
}
