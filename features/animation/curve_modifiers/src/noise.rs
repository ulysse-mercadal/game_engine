use crate::{at_least, detail, number, one_of, value};
use animation_types::{CurveModifier, ModifiedCurve, Parameter, ParameterKind};

/// Shakes the value, always in the same way for the same settings.
pub struct Noise;

const BLENDS: &[&str] = &["Add", "Replace", "Subtract", "Multiply"];
const REPLACE: f32 = 1.0;
const SUBTRACT: f32 = 2.0;
const MULTIPLY: f32 = 3.0;

impl CurveModifier for Noise {
    fn id(&self) -> &'static str {
        "noise"
    }

    fn label(&self) -> &'static str {
        "Noise"
    }

    fn parameters(&self) -> &'static [Parameter] {
        const {
            &[
                value("strength", "Strength", 1.0),
                at_least("size", "Size", 10.0, 0.01),
                detail(one_of("blend", "Blend", 0.0, BLENDS)),
                detail(number("offset", "Frame offset", 0.0)),
                detail(number("phase", "Variation", 1.0)),
                Parameter {
                    name: "detail",
                    label: "Detail",
                    default: 0.0,
                    kind: ParameterKind::Count {
                        lowest: 0.0,
                        highest: 8.0,
                    },
                    is_detail: true,
                },
            ]
        }
    }

    fn value(&self, curve: &ModifiedCurve, frame: f32) -> f32 {
        let size = curve.setting("size").max(0.01);
        let place = (frame - curve.setting("offset")) / size;
        let layers = curve.setting("detail").clamp(0.0, 8.0) as u32 + 1;
        let noise = layered(place, curve.setting("phase"), layers) * curve.setting("strength");
        let value = (curve.below)(frame);
        match curve.setting("blend") {
            REPLACE => noise,
            SUBTRACT => value - noise,
            MULTIPLY => value * noise,
            _ => value + noise,
        }
    }
}

/// Several noises added together. Each layer is twice as fast and half as strong as the
/// one before.
///
/// # Arguments
///
/// * `place` - Where to look.
/// * `phase` - What makes this noise different from others.
/// * `layers` - How many layers there are, at most 32.
fn layered(place: f32, phase: f32, layers: u32) -> f32 {
    let layers = (0..layers).map(|layer| {
        let scale = (1_u32 << layer) as f32;
        smooth_noise(place * scale, phase.to_bits().wrapping_add(layer)) / scale
    });
    layers.sum()
}

/// Goes smoothly between random values from -0.5 to 0.5.
///
/// # Arguments
///
/// * `place` - Where to look. There is a new random value at each whole number.
/// * `seed` - What makes this noise different from others.
fn smooth_noise(place: f32, seed: u32) -> f32 {
    let cell = place.floor();
    let inside = place - cell;
    let random = |cell: f32| random(cell as i32 as u32, seed);
    let (start, end) = (random(cell), random(cell + 1.0));
    let weight = inside * inside * (3.0 - 2.0 * inside);
    start + (end - start) * weight
}

/// A number from -0.5 to 0.5, always the same for the same arguments.
///
/// # Arguments
///
/// * `cell` - The number of the value.
/// * `seed` - What makes this noise different from others.
fn random(cell: u32, seed: u32) -> f32 {
    let mut bits = cell.wrapping_mul(0x9E37_79B9) ^ seed.wrapping_mul(0x85EB_CA6B);
    for _ in 0..2 {
        bits = (bits ^ (bits >> 15)).wrapping_mul(0x2C1B_3C6D);
        bits ^= bits >> 13;
    }
    bits as f32 / u32::MAX as f32 - 0.5
}
