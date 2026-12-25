//! `distance` goes from 0 at the center of the brush to 1 at its border.

use paint_editor_types::FalloffShape;
use paint_types::Falloff;

pub fn all() -> impl Iterator<Item = FalloffShape> {
    let all: [(&'static str, &'static str, Falloff); 9] = [
        ("brushes.smooth", "Smooth curve", smooth),
        ("brushes.smoother", "Smoother", smoother),
        ("brushes.sphere", "Sphere", sphere),
        ("brushes.root", "Root", |distance| (1.0 - distance).sqrt()),
        ("brushes.sharp", "Sharp curve", |distance| {
            (1.0 - distance).powi(2)
        }),
        ("brushes.linear", "Linear", |distance| 1.0 - distance),
        ("brushes.sharper", "Sharper", |distance| {
            (1.0 - distance).powi(4)
        }),
        ("brushes.inverse_square", "Inverse square", inverse_square),
        ("brushes.constant", "Constant", |_| 1.0),
    ];
    (0..)
        .zip(all)
        .map(|(order, (id, label, falloff))| FalloffShape {
            id,
            label,
            order,
            falloff,
        })
}

fn smooth(distance: f32) -> f32 {
    let near = 1.0 - distance;
    near * near * (3.0 - 2.0 * near)
}

fn smoother(distance: f32) -> f32 {
    let near = 1.0 - distance;
    near.powi(3) * (near * (near * 6.0 - 15.0) + 10.0)
}

fn sphere(distance: f32) -> f32 {
    (1.0 - distance * distance).max(0.0).sqrt()
}

fn inverse_square(distance: f32) -> f32 {
    let near = 1.0 - distance;
    near * (2.0 - near)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_gets_weaker_from_the_center() {
        for FalloffShape { id, falloff, .. } in all() {
            assert_eq!(falloff(0.0), 1.0, "{id}");
            let is_constant = id == "brushes.constant";
            assert_eq!(falloff(1.0), if is_constant { 1.0 } else { 0.0 }, "{id}");
            let steps: Vec<_> = (0..=20).map(|step| falloff(step as f32 / 20.0)).collect();
            assert!(steps.is_sorted_by(|a, b| a >= b), "{id}: {steps:?}");
        }
    }
}
