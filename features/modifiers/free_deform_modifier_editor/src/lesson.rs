//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new(
    "Pulls a few points, and the rest follows without losing its details",
    sample,
);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    const TOP: f32 = 0.6;
    let column = Sample::column(8, 12, 0.22, 2.0 * TOP);
    let column = column.weighted(|[_, y, _]| f32::from(y.abs() > TOP - 0.01));
    let end = [0.5 * part, TOP - 0.2 * part, 0.0];
    let pull = |[x, y, z]: [f32; 3]| match y > TOP - 0.01 {
        true => [x + end[0], y + end[1] - TOP, z],
        false => [x, y, z],
    };
    column
        .clone()
        .moved(pull)
        .edited_as(column)
        .set("anchors", Sample::GROUP)
        .set("repeat", 30)
        .dot([0.0, -TOP, 0.0])
        .dot(end)
}
