use editor_api::ui_kit::Icon;
use glam::Vec4;
use paint_editor_types::{BrushDefaults, BrushKind, Reach};
use paint_types::Sample;

/// How far a pixel looks for the colors around it.
const BLUR: u32 = 2;

const DRAW: BrushKind = BrushKind {
    id: "brushes.draw",
    label: "Draw",
    icon: Icon::Brush,
    order: 0,
    effect: |sample| Some(sample.color),
    reach: Reach::Circle,
    has_color: true,
    has_source: false,
    builds_up: None,
    defaults: BrushDefaults {
        strength: 1.0,
        spacing: 0.1,
    },
    is_quick: false,
};

pub const ALL: [BrushKind; 5] = [
    DRAW,
    BrushKind {
        id: "brushes.blur",
        label: "Blur",
        icon: Icon::Blur,
        order: 10,
        effect: |sample| Some(sample.pixels.around(sample.pixel, BLUR)),
        has_color: false,
        builds_up: Some(true),
        defaults: BrushDefaults {
            strength: 0.5,
            spacing: 0.1,
        },
        is_quick: true,
        ..DRAW
    },
    BrushKind {
        id: "brushes.smear",
        label: "Smear",
        icon: Icon::Smear,
        order: 20,
        effect: smear,
        has_color: false,
        builds_up: Some(true),
        defaults: BrushDefaults {
            strength: 0.8,
            spacing: 0.05,
        },
        ..DRAW
    },
    BrushKind {
        id: "brushes.clone",
        label: "Clone",
        icon: Icon::Clone,
        order: 30,
        effect: copy,
        has_color: false,
        has_source: true,
        builds_up: Some(false),
        ..DRAW
    },
    BrushKind {
        id: "brushes.fill",
        label: "Fill",
        icon: Icon::Fill,
        order: 40,
        reach: Reach::Area,
        builds_up: Some(false),
        ..DRAW
    },
];

/// Takes along what was where the brush comes from.
///
/// # Arguments
///
/// * `sample` - What the brush knows about the pixel.
fn smear(sample: &Sample) -> Option<Vec4> {
    let from = sample.canvas.at(sample.place - sample.motion)?;
    Some(sample.pixels.at(from))
}

/// Copies the image as it was, or a stroke that crosses its source would copy itself.
///
/// # Arguments
///
/// * `sample` - What the brush knows about the pixel.
fn copy(sample: &Sample) -> Option<Vec4> {
    let from = sample.canvas.at(sample.place + sample.source?)?;
    Some(sample.before.at(from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{UVec2, Vec2};
    use paint_types::{Brush, FlatCanvas, Pixels, Stroke};
    use std::sync::Arc;

    /// White on the left, black on the right.
    fn image() -> Pixels {
        let row = [[255; 4].repeat(16), [0, 0, 0, 255].repeat(16)].concat();
        Pixels::new([32, 8], row.repeat(8))
    }

    /// Red of the pixels of a row, after a stroke from left to right.
    ///
    /// # Arguments
    ///
    /// * `id` - The brush.
    /// * `source` - From the brush to what it copies.
    fn painted(id: &str, source: Option<Vec2>) -> Vec<u8> {
        let canvas = FlatCanvas {
            size: UVec2::new(32, 8),
            origin: Vec2::ZERO,
            scale: 1.0,
        };
        let kind = ALL.iter().find(|it| it.id == id).unwrap();
        let brush = Brush {
            effect: kind.effect,
            blend: |under, over, amount| under.lerp(over, amount),
            falloff: |_| 1.0,
            color: Vec4::W,
            radius: 2.0,
            strength: 1.0,
            spacing: 0.25,
            builds_up: kind.builds_up.unwrap_or(false),
            channels: [true; 4],
            source,
        };
        let mut stroke = Stroke::new(image(), Arc::default());
        for x in [12.0, 20.0] {
            stroke.go_to(Vec2::new(x, 4.0), &brush, &[&canvas]);
        }
        let after = stroke.finish().after;
        let row = after[0].pixels.chunks(4).skip(4 * 32).take(32);
        row.map(|pixel| pixel[0]).collect()
    }

    /// Without a source, or out of the image, nothing is copied.
    #[test]
    fn each_brush_has_its_effect() {
        let draw = painted("brushes.draw", None);
        assert_eq!((draw[4], draw[13], draw[20]), (255, 0, 0));
        let blur = painted("brushes.blur", None);
        assert!((1..255).contains(&blur[15]) && (1..255).contains(&blur[16]));
        assert_eq!((blur[4], blur[28]), (255, 0));
        let smear = painted("brushes.smear", None);
        assert!(smear[18] > 200, "{smear:?}");
        let copy = painted("brushes.clone", Some(Vec2::new(-10.0, 0.0)));
        assert_eq!((copy[20], copy[28]), (255, 0));
        assert_eq!(painted_or_none(None), 0);
        assert_eq!(painted_or_none(Some(Vec2::new(0.0, 90.0))), 0);
    }

    /// How many pixels the brush that copies changes.
    ///
    /// # Arguments
    ///
    /// * `source` - From the brush to what it copies.
    fn painted_or_none(source: Option<Vec2>) -> usize {
        let canvas = FlatCanvas {
            size: UVec2::new(32, 8),
            origin: Vec2::ZERO,
            scale: 1.0,
        };
        let sample = Sample {
            canvas: &canvas,
            pixels: &image(),
            before: &image(),
            pixel: UVec2::ZERO,
            place: Vec2::ONE,
            color: Vec4::ONE,
            motion: Vec2::ZERO,
            source,
        };
        copy(&sample).into_iter().count()
    }
}
