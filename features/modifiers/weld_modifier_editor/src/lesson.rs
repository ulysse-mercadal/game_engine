//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Joins the vertices that are too close", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let gap = 0.12 * (1.0 - (part * 1.6).min(1.0)) + 0.002;
    let square = |[x, z]: [f32; 2]| {
        let corner = move |[across, up]: [f32; 2]| {
            [
                x * (gap / 2.0 + across * 0.7),
                0.0,
                z * (gap / 2.0 + up * 0.7),
            ]
        };
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]].map(corner)
    };
    let sides = [[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]];
    let places = sides.into_iter().flat_map(square).map(Into::into).collect();
    let faces: Vec<_> = (0..4_u32)
        .map(|square| {
            let mut face: Vec<_> = (0..4).map(|corner| square * 4 + corner).collect();
            if square % 2 == 0 {
                face.reverse();
            }
            face
        })
        .collect();
    let sample = Sample::new(places, &faces, &[]).set("distance", 0.01);
    let middle = sides.map(|[x, z]| [x * gap / 2.0, 0.0, z * gap / 2.0]);
    let sample = middle.into_iter().fold(sample, Sample::dot);
    sample.says(format!("{gap:.2} m"))
}
