//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Deforms with a simple cage around the mesh", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let corner = |index: u32| {
        let side = |axis: u32| if index >> axis & 1 == 1 { 0.55 } else { -0.55 };
        let up = side(1) / 1.1 + 0.5;
        let wide = 1.0 + 0.5 * part * (up - 0.35);
        [side(0) * wide + 0.3 * part * up, side(1), side(2) * wide]
    };
    let corners: Vec<_> = (0..8).map(corner).collect();
    let edges = [
        [0, 1],
        [0, 2],
        [0, 4],
        [1, 3],
        [1, 5],
        [2, 3],
        [2, 6],
        [3, 7],
        [4, 5],
        [4, 6],
        [5, 7],
        [6, 7],
    ];
    Sample::ball(16, 10)
        .moved(|place| place.map(|along| along * 0.75))
        .set_object("cage", Sample::OTHER)
        .with_mesh(Sample::OTHER, [0.0; 3], Sample::lines(&corners, &edges))
}
