use crate::{number, toggle, value};
use animation_types::{CurveModifier, ModifiedCurve, Parameter};

/// Keeps the curve between two values, and between two frames.
pub struct Limits;

impl CurveModifier for Limits {
    fn id(&self) -> &'static str {
        "limits"
    }

    fn label(&self) -> &'static str {
        "Limits"
    }

    fn parameters(&self) -> &'static [Parameter] {
        const {
            &[
                toggle("has_lowest", "Limit the lowest value"),
                value("lowest", "Lowest value", 0.0),
                toggle("has_highest", "Limit the highest value"),
                value("highest", "Highest value", 0.0),
                toggle("has_first", "Limit the first frame"),
                number("first", "First frame", 0.0),
                toggle("has_last", "Limit the last frame"),
                number("last", "Last frame", 0.0),
            ]
        }
    }

    fn value(&self, curve: &ModifiedCurve, frame: f32) -> f32 {
        let bounded = |value: f32, [has_low, low, has_high, high]: [&str; 4]| {
            let low = match curve.is_set(has_low) {
                true => curve.setting(low),
                false => f32::NEG_INFINITY,
            };
            let high = match curve.is_set(has_high) {
                true => curve.setting(high),
                false => f32::INFINITY,
            };
            value.max(low).min(high)
        };
        let frame = bounded(frame, ["has_first", "first", "has_last", "last"]);
        let value = (curve.below)(frame);
        bounded(value, ["has_lowest", "lowest", "has_highest", "highest"])
    }
}
