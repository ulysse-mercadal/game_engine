//! The keys and the curves that the user selected, for what they ask to do with them.

use super::Canvas;
use crate::keying::Wanted;
use crate::session::{CurveSet, KeySet, Session};
use crate::shown::Shown;
use editor_api::PanelContext;
use engine_api::ecs::Entity;
use glam::{Vec2, vec2};
use scene_types::Transform as Place;

impl Canvas {
    /// The selected keys that are there: those of a hidden curve do not change.
    ///
    /// # Arguments
    ///
    /// * `session` - What the panels remember.
    pub(super) fn chosen_keys(&self, session: &Session) -> KeySet {
        let mut chosen = session.keys.clone();
        if self.has_values {
            chosen.retain(|entity, target| !session.hidden.contains(entity, target));
        }
        chosen
    }

    /// The same without those of locked curves, for a change.
    ///
    /// # Arguments
    ///
    /// * `shown` - The curves of the list.
    /// * `session` - What is selected.
    pub(super) fn free_keys(&self, shown: &Shown, session: &Session) -> KeySet {
        let mut keys = self.chosen_keys(session);
        keys.retain(|entity, target| {
            let mut channels = shown.channels.iter();
            channels
                .any(|it| it.entity == entity && it.curve.target == *target && !it.curve.is_locked)
        });
        keys
    }

    /// The selected curves, or those of the selected keys.
    ///
    /// # Arguments
    ///
    /// * `shown` - What the panel lists.
    /// * `session` - What the panels remember.
    pub(super) fn chosen_curves(&self, shown: &Shown, session: &Session) -> CurveSet {
        if !session.curves.is_empty() {
            return session.curves.clone();
        }
        let mut curves = CurveSet::default();
        for channel in self.visible(shown, session) {
            let target = &channel.curve.target;
            if session.keys.of(channel.entity, target).is_some() {
                curves.set(channel.entity, target, true);
            }
        }
        curves
    }

    /// What gets a key: the selected curves, or all of them, or else where objects are.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    pub(super) fn wanted(
        &self,
        ctx: &PanelContext,
        session: &Session,
        shown: &Shown,
    ) -> Vec<Wanted> {
        if !session.curves.is_empty() {
            let curves = session.curves.iter();
            return curves
                .map(|(it, target)| Wanted::curve(it, target))
                .collect();
        }
        if shown.channels.is_empty() {
            return placement(ctx.selection.entities());
        }
        let channels = self.visible(shown, session).into_iter();
        channels
            .map(|it| Wanted::curve(it.entity, &it.curve.target))
            .collect()
    }

    /// The point that does not move while keys are scaled: the current frame, or the
    /// middle of the selected keys in the graph.
    ///
    /// # Arguments
    ///
    /// * `shown` - What the panel lists.
    /// * `session` - What the panels remember.
    pub(super) fn pivot(&self, shown: &Shown, session: &Session) -> Vec2 {
        if !self.has_values {
            return vec2(session.frame, 0.0);
        }
        let mut points = Vec::new();
        for channel in self.visible(shown, session) {
            let chosen = session.keys.of(channel.entity, &channel.curve.target);
            let chosen = chosen.into_iter().flatten();
            let chosen = chosen.filter_map(|index| channel.curve.keys.get(*index));
            points.extend(chosen.map(|key| key.point() * vec2(1.0, channel.factor)));
        }
        let low = points.iter().copied().reduce(Vec2::min);
        let high = points.iter().copied().reduce(Vec2::max);
        (low.unwrap_or_default() + high.unwrap_or_default()) / 2.0
    }

    /// The closest frame that has a key, on a side of the current one.
    ///
    /// # Arguments
    ///
    /// * `shown` - What the panel lists.
    /// * `session` - What the panels remember.
    /// * `is_next` - Whether to look after the current frame, and not before.
    pub(super) fn neighbor(&self, shown: &Shown, session: &Session, is_next: bool) -> Option<f32> {
        /// Keys closer than that are on the current frame.
        const SAME: f32 = 0.01;
        let now = session.frame;
        let channels = self.visible(shown, session).into_iter();
        let frames = channels.flat_map(|it| it.curve.keys.iter().map(|key| key.frame));
        match is_next {
            true => frames.filter(|it| *it > now + SAME).min_by(f32::total_cmp),
            false => frames.filter(|it| *it < now - SAME).max_by(f32::total_cmp),
        }
    }

    /// Selects some of the keys that are there, and no curve.
    ///
    /// # Arguments
    ///
    /// * `session` - What the panels remember.
    /// * `shown` - What the panel lists.
    /// * `is_chosen` - Whether to select a key, from whether it was selected.
    pub(super) fn select_each(
        &self,
        session: &mut Session,
        shown: &Shown,
        is_chosen: fn(bool) -> bool,
    ) {
        let old = std::mem::take(&mut session.keys);
        session.curves = CurveSet::default();
        for channel in self.visible(shown, session) {
            let target = &channel.curve.target;
            for index in 0..channel.curve.keys.len() {
                if is_chosen(old.contains(channel.entity, target, index)) {
                    session.keys.add(channel.entity, target, index);
                }
            }
        }
    }
}

/// The place, the rotation and the scale of objects, to add keys for them.
///
/// # Arguments
///
/// * `entities` - The objects.
pub fn placement(entities: &[Entity]) -> Vec<Wanted> {
    use engine_api::ecs::Component;
    let properties = ["translation", "rotation", "scale"];
    let entities = entities.iter();
    entities
        .flat_map(|entity| properties.map(|it| Wanted::whole(*entity, Place::ID, it)))
        .collect()
}
