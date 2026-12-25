use crate::{number, one_of, toggle, value};
use animation_types::{CurveModifier, ModifiedCurve, Parameter};

/// A formula of the frame, instead of the keys or added to them.
pub struct Function;

const FUNCTIONS: &[&str] = &[
    "Sine",
    "Cosine",
    "Tangent",
    "Square root",
    "Natural logarithm",
    "Normalised sine",
];

impl CurveModifier for Function {
    fn id(&self) -> &'static str {
        "function"
    }

    fn label(&self) -> &'static str {
        "Function"
    }

    fn parameters(&self) -> &'static [Parameter] {
        const {
            &[
                one_of("function", "Function", 0.0, FUNCTIONS),
                toggle("adds", "Add to the curve"),
                value("amplitude", "Amplitude", 1.0),
                number("speed", "Speed", 1.0),
                number("phase", "Phase", 0.0),
                value("offset", "Value offset", 0.0),
            ]
        }
    }

    /// The square root and the logarithm give 0 where they have no value, and the
    /// normalized sine gives 1 at 0.
    fn value(&self, curve: &ModifiedCurve, frame: f32) -> f32 {
        let x = frame * curve.setting("speed") + curve.setting("phase");
        let result = match curve.setting("function") as u32 {
            0 => x.sin(),
            1 => x.cos(),
            2 => x.tan(),
            3 => x.max(0.0).sqrt(),
            4 if x <= 0.0 => 0.0,
            4 => x.ln(),
            _ if x == 0.0 => 1.0,
            _ => x.sin() / x,
        };
        let value = result * curve.setting("amplitude") + curve.setting("offset");
        match curve.is_set("adds") {
            true => (curve.below)(frame) + value,
            false => value,
        }
    }
}
