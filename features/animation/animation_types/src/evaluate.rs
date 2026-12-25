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
    /// Finds the interpolations and the modifiers of the plugins.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins bring.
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

    /// The value of a curve with its modifiers. `None` for a curve without keys, or if
    /// the value is not finite.
    ///
    /// # Arguments
    ///
    /// * `curve` - The curve.
    /// * `frame` - The frame.
    pub fn value(&self, curve: &Curve, frame: f32) -> Option<f32> {
        let ends = curve.ends()?;
        let modifiers: Vec<_> = curve.modifiers.iter().filter(|it| it.is_on).collect();
        let keys = |frame| self.between_keys(curve, frame);
        Some(self.modified(&modifiers, ends, &keys, frame)).filter(|value| value.is_finite())
    }

    /// Whether the handles of a key change something on its right.
    ///
    /// # Arguments
    ///
    /// * `key` - The key.
    pub fn has_handles(&self, key: &Key) -> bool {
        let interpolation = self.interpolations.get(key.interpolation.as_str());
        interpolation.is_some_and(|it| it.call(|it| it.has_handles()).unwrap_or(false))
    }

    /// Whether the easing of a key changes something.
    ///
    /// # Arguments
    ///
    /// * `key` - The key.
    pub fn has_easing(&self, key: &Key) -> bool {
        let interpolation = self.interpolations.get(key.interpolation.as_str());
        interpolation.is_some_and(|it| it.call(|it| it.has_easing()).unwrap_or(false))
    }

    /// The value of a curve without its modifiers. On the last key, or outside of the
    /// keys, it follows the slope of that side.
    ///
    /// # Arguments
    ///
    /// * `curve` - The curve.
    /// * `frame` - The frame.
    fn between_keys(&self, curve: &Curve, frame: f32) -> f32 {
        let keys = &curve.keys;
        let after = keys.partition_point(|key| key.frame <= frame);
        match (after.checked_sub(1).map(|it| &keys[it]), keys.get(after)) {
            (Some(before), Some(after)) => self.on_segment(before, after, frame),
            (Some(last), None) => last.value + self.slope(curve, false) * (frame - last.frame),
            (None, Some(first)) => first.value + self.slope(curve, true) * (frame - first.frame),
            (None, None) => 0.0,
        }
    }

    /// The value between two keys. It is on a straight line if the plugin of the
    /// interpolation is not there.
    ///
    /// # Arguments
    ///
    /// * `before` - The key before the frame.
    /// * `after` - The key after the frame.
    /// * `frame` - The frame.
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
        value.unwrap_or_else(|| segment.at(segment.progress(frame)))
    }

    /// In which direction the curve goes on, before the first key or after the last
    /// one. It is the one of the handle that no segment uses, if the key has handles.
    ///
    /// # Arguments
    ///
    /// * `curve` - The curve.
    /// * `is_before` - Whether it is for the side before the first key.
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
        let handle = if is_before { end.left } else { end.right };
        let offset = match self.has_handles(end) && handle.offset.x != 0.0 {
            true => handle.offset,
            false if end.interpolation == LINEAR => next.point() - end.point(),
            false => return 0.0,
        };
        offset.y / offset.x
    }

    /// The value after some modifiers. The last one sees what the others did, and one
    /// whose plugin is not there changes nothing.
    ///
    /// # Arguments
    ///
    /// * `modifiers` - The modifiers, in order.
    /// * `ends` - The first and the last point of the curve.
    /// * `keys` - Gives the value at a frame without any modifier.
    /// * `frame` - The frame.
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
