use crate::one_of;
use animation_types::{CurveModifier, ModifiedCurve, Parameter, ParameterKind};

/// Plays the keys again and again, before the first one and after the last one.
pub struct Cycles;

const MODES: &[&str] = &[
    "No cycles",
    "Repeat the motion",
    "Repeat with offset",
    "Repeat mirrored",
];
const NO_CYCLES: f32 = 0.0;
const REPEAT: f32 = 1.0;
const WITH_OFFSET: f32 = 2.0;
const MIRRORED: f32 = 3.0;

/// A setting for a number of cycles.
///
/// # Arguments
///
/// * `name` - Its name in the files.
/// * `label` - Its name for the user.
const fn count(name: &'static str, label: &'static str) -> Parameter {
    let kind = ParameterKind::Count {
        lowest: 0.0,
        highest: 32767.0,
    };
    Parameter {
        name,
        label,
        default: 0.0,
        kind,
        is_detail: false,
    }
}

impl CurveModifier for Cycles {
    fn id(&self) -> &'static str {
        "cycles"
    }

    fn label(&self) -> &'static str {
        "Cycles"
    }

    fn parameters(&self) -> &'static [Parameter] {
        const {
            &[
                one_of("before", "Before", REPEAT, MODES),
                count("before_count", "Count before (0: no end)"),
                one_of("after", "After", REPEAT, MODES),
                count("after_count", "Count after (0: no end)"),
            ]
        }
    }

    /// Past the last cycle, the curve keeps its value. The end of a cycle after the
    /// keys is the last key rather than the first one.
    fn value(&self, curve: &ModifiedCurve, frame: f32) -> f32 {
        let [first, last] = curve.ends;
        let length = last.x - first.x;
        let (mode, count) = if frame < first.x {
            (curve.setting("before"), curve.setting("before_count"))
        } else if frame > last.x {
            (curve.setting("after"), curve.setting("after_count"))
        } else {
            return (curve.below)(frame);
        };
        if mode == NO_CYCLES || length <= 0.0 {
            return (curve.below)(frame);
        }
        let furthest = count * length;
        let frame = match count > 0.0 {
            true => frame.clamp(first.x - furthest, last.x + furthest),
            false => frame,
        };
        let turns = (frame - first.x) / length;
        let cycle = match frame > last.x {
            true => turns.ceil() - 1.0,
            false => turns.floor(),
        };
        let inside = frame - cycle * length;
        if mode == MIRRORED && cycle.rem_euclid(2.0) == 1.0 {
            return (curve.below)(first.x + last.x - inside);
        }
        let value = (curve.below)(inside);
        match mode == WITH_OFFSET {
            true => value + (last.y - first.y) * cycle,
            false => value,
        }
    }
}
