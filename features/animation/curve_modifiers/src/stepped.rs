use crate::{at_least, number};
use animation_types::{CurveModifier, ModifiedCurve, Parameter};

/// Only changes the value every few frames, as in stop motion.
pub struct Stepped;

impl CurveModifier for Stepped {
    fn id(&self) -> &'static str {
        "stepped"
    }

    fn label(&self) -> &'static str {
        "Stepped"
    }

    fn parameters(&self) -> &'static [Parameter] {
        const {
            &[
                at_least("size", "Frames of a step", 2.0, 0.01),
                number("offset", "Frame offset", 0.0),
            ]
        }
    }

    fn value(&self, curve: &ModifiedCurve, frame: f32) -> f32 {
        let (size, offset) = (curve.setting("size").max(0.01), curve.setting("offset"));
        (curve.below)(((frame - offset) / size).floor() * size + offset)
    }
}
