//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Smooths the folds that a deformation left", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let repeat = (part * 12.0).round() as u32;
    let column = Sample::column(12, 18, 0.24, 1.4);
    column
        .clone()
        .moved(bent)
        .shaken(0.045)
        .edited_as(column)
        .set("repeat", repeat)
        .says(format!("× {repeat}"))
}

/// Where a place of a straight column is once it is bent to the right.
///
/// # Arguments
///
/// * `x` - How far to the right the place is.
/// * `y` - How high it is.
/// * `z` - How far to the front it is.
fn bent([x, y, z]: [f32; 3]) -> [f32; 3] {
    const LENGTH: f32 = 1.4;
    let turn = (y / LENGTH + 0.5) * 1.3;
    let radius = LENGTH / 1.3;
    let (sin, cos) = turn.sin_cos();
    let away = radius - x;
    [radius - away * cos - 0.35, away * sin - 0.5, z]
}
