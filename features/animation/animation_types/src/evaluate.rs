use crate::{
    AppliedModifier, Curve, CurveModifier, CurveModifiers, Extrapolation, Interpolation,
    Interpolations, Key, LINEAR, ModifiedCurve, Segment,
};
use engine_api::{Extension, Extensions};
use std::collections::HashMap;

/// Computes the value of curves, with what plugins brought for it.
pub struct Evaluator<'a> {
    interpolations: HashMap<&'static str, Extension<'a, dyn Interpolation>>,
    modifiers: HashMap<&'static str, Extension<'a, dyn CurveModifier>>,
}

impl<'a> Evaluator<'a> {
    pub fn new(extensions: &'a Extensions) -> Self {
        let interpolations = extensions.get::<Interpolations>();
        let interpolations = interpolations.filter_map(|it| Some((it.call(|it| it.id())?, it)));
        let modifiers = extensions.get::<CurveModifiers>();
        let modifiers = modifiers.filter_map(|it| Some((it.call(|it| it.id())?, it)));
        Self {
            interpolations: interpolations.collect(),
            modifiers: modifiers.collect(),
        }
    }

    /// `None` for a curve without keys.
    pub fn value(&self, curve: &Curve, frame: f32) -> Option<f32> {
        let ends = curve.ends()?;
        let modifiers: Vec<_> = curve.modifiers.iter().filter(|it| it.is_on).collect();
        let keys = |frame| self.between_keys(curve, frame);
        Some(self.modified(&modifiers, ends, &keys, frame)).filter(|value| value.is_finite())
    }

    /// Whether the handles of a key change something on its right.
    pub fn has_handles(&self, key: &Key) -> bool {
        let interpolation = self.interpolations.get(key.interpolation.as_str());
        interpolation.is_some_and(|it| it.call(|it| it.has_handles()).unwrap_or(false))
    }

    /// Whether the easing of a key changes something.
    pub fn has_easing(&self, key: &Key) -> bool {
        let interpolation = self.interpolations.get(key.interpolation.as_str());
        interpolation.is_some_and(|it| it.call(|it| it.has_easing()).unwrap_or(false))
    }

    /// Without the modifiers.
    fn between_keys(&self, curve: &Curve, frame: f32) -> f32 {
        let keys = &curve.keys;
        let after = keys.partition_point(|key| key.frame <= frame);
        match (after.checked_sub(1).map(|it| &keys[it]), keys.get(after)) {
            (Some(before), Some(after)) => self.on_segment(before, after, frame),
            // On the last key, or on a side.
            (Some(last), None) => last.value + self.slope(curve, false) * (frame - last.frame),
            (None, Some(first)) => first.value + self.slope(curve, true) * (frame - first.frame),
            (None, None) => 0.0,
        }
    }

    fn on_segment(&self, before: &Key, after: &Key, frame: f32) -> f32 {
        let segment = Segment {
            start: before.point(),
            start_handle: before.point() + before.right.offset,
            end_handle: after.point() + after.left.offset,
            end: after.point(),
            easing: before.easing,
        };
        let chosen = self.interpolations.get(before.interpolation.as_str());
        let value = chosen.and_then(|chosen| chosen.call(|it| it.value(&segment, frame)));
        // A straight line if its plugin is not there.
        value.unwrap_or_else(|| segment.at(segment.progress(frame)))
    }

    /// In which direction the curve goes on, before the first key or after the last one.
    fn slope(&self, curve: &Curve, is_before: bool) -> f32 {
        if curve.extrapolation == Extrapolation::Constant {
            return 0.0;
        }
        let keys = &curve.keys;
        let (first, second) = match is_before {
            true => (keys.first(), keys.get(1)),
            false => (keys.last(), keys.len().checked_sub(2).map(|it| &keys[it])),
        };
        let (Some(end), Some(next)) = (first, second) else {
            return 0.0;
        };
        // The handle that no segment uses.
        let handle = if is_before { end.left } else { end.right };
        let offset = match self.has_handles(end) && handle.offset.x != 0.0 {
            true => handle.offset,
            false if end.interpolation == LINEAR => next.point() - end.point(),
            false => return 0.0,
        };
        offset.y / offset.x
    }

    fn modified(
        &self,
        modifiers: &[&AppliedModifier],
        ends: [glam::Vec2; 2],
        keys: &dyn Fn(f32) -> f32,
        frame: f32,
    ) -> f32 {
        let Some((last, before)) = modifiers.split_last() else {
            return keys(frame);
        };
        let below = |frame| self.modified(before, ends, keys, frame);
        let modifier = self.modifiers.get(last.kind.as_str());
        let value = modifier.and_then(|modifier| {
            let parameters = modifier.call(|it| it.parameters())?;
            let curve = ModifiedCurve {
                below: &below,
                ends,
                parameters,
                settings: &last.settings,
            };
            modifier.call(|it| it.value(&curve, frame))
        });
        value.unwrap_or_else(|| below(frame))
    }
}
