use crate::fields::Edit;
use editor_api::egui::emath::Numeric;
use editor_api::egui::{DragValue, Response, Ui};
use engine_api::ecs::Value;
use glam::{EulerRot, Quat};
use serde_json::Number;

/// Edits a number of the Rust type `kind`. Whole numbers stay in the range of the type.
pub fn edit(ui: &mut Ui, number: &mut Number, kind: &str) -> Option<Edit> {
    macro_rules! whole {
        ($type:ty) => {{
            let current = number.as_i128()?;
            let mut value = <$type>::try_from(current).ok()?;
            let edit = drag(ui, &mut value, 0.2);
            *number = value.into();
            edit
        }};
    }
    match kind {
        "f32" => {
            let mut value = number.as_f64()? as f32;
            let edit = drag_float(ui, &mut value)?;
            *number = Number::from_f64(value.into())?;
            Some(edit)
        }
        "u8" => whole!(u8),
        "u16" => whole!(u16),
        "u32" => whole!(u32),
        "u64" => whole!(u64),
        "usize" => whole!(usize),
        "i8" => whole!(i8),
        "i16" => whole!(i16),
        "i32" => whole!(i32),
        "i64" => whole!(i64),
        "isize" => whole!(isize),
        // The type is unknown.
        _ if !number.is_f64() => whole!(i64),
        _ => {
            let mut value = number.as_f64()?;
            let edit = drag_float(ui, &mut value)?;
            *number = Number::from_f64(value)?;
            Some(edit)
        }
    }
}

/// Edits a quaternion as angles in degrees.
pub fn edit_rotation(ui: &mut Ui, items: &mut [Value]) -> Option<Edit> {
    let parts: Vec<_> = items.iter().filter_map(Value::as_f64).collect();
    let [x, y, z, w] = parts[..] else {
        return None;
    };
    let rotation = Quat::from_xyzw(x as f32, y as f32, z as f32, w as f32);
    // Several angles give the same rotation. Those that the user chose are kept for as
    // long as the rotation is the one they gave.
    let id = ui.scope_id().with("angles");
    let chosen = ui.data(|data| data.get_temp::<[f32; 3]>(id));
    let is_current = |angles: &[f32; 3]| from_angles(*angles).abs_diff_eq(rotation, 1e-4);
    let mut angles = chosen
        .filter(is_current)
        .unwrap_or_else(|| to_angles(rotation));
    let edit = ui.horizontal_wrapped(|ui| {
        let edits = angles.each_mut().map(|angle| {
            let widget = DragValue::new(angle).speed(0.5).suffix("°");
            edit_of(&ui.add(widget.update_while_editing(false)))
        });
        edits.into_iter().flatten().next()
    });
    let edit = edit.inner?;
    ui.data_mut(|data| data.insert_temp(id, angles));
    let changed = from_angles(angles)
        .to_array()
        .map(|part| f64::from(part).into());
    items.clone_from_slice(&changed);
    Some(edit)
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

/// Large numbers change faster.
fn drag_float<N: Numeric>(ui: &mut Ui, value: &mut N) -> Option<Edit> {
    let speed = value.to_f64().abs().max(1.0) * 0.01;
    drag(ui, value, speed)
}

fn drag<N: Numeric>(ui: &mut Ui, value: &mut N, speed: f64) -> Option<Edit> {
    let widget = DragValue::new(value).speed(speed);
    edit_of(&ui.add(widget.update_while_editing(false)))
}

fn edit_of(response: &Response) -> Option<Edit> {
    let edit = match response.dragged() {
        true => Edit::Dragged(response.id),
        false => Edit::Done,
    };
    response.changed().then_some(edit)
}
