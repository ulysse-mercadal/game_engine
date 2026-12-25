use crate::{Clip, Pose};
use glam::{Quat, Vec3};
use scene_types::Transform;
use std::collections::{BTreeMap, HashSet};

/// Where a bone goes. The parts that nothing moves have no value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PartialPlace {
    pub translation: Option<Vec3>,
    pub rotation: Option<Quat>,
    pub scale: Option<Vec3>,
}

/// How a clip goes with those before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    /// Takes their place: what it does not move goes back to rest.
    Replace,
    /// Takes the place of what it moves, and leaves the rest.
    Cover,
    /// Adds how far it is from its own start.
    Add,
}

/// A clip at a moment, to mix with others.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipSample {
    /// Name of the [`Clip`].
    pub clip: String,
    /// In seconds.
    pub moment: f32,
    /// From 0 to 1.
    pub weight: f32,
    pub mix: Mix,
    /// Only for this bone and those below. Empty for all of them.
    pub below: String,
}

/// What the bones of a model do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlendedPose {
    /// By name.
    pub bones: BTreeMap<String, PartialPlace>,
}

impl PartialPlace {
    /// Moves a bone there, and leaves the parts that have no value.
    ///
    /// # Arguments
    ///
    /// * `place` - Of the bone.
    pub fn apply(&self, place: &mut Transform) {
        place.translation = self.translation.unwrap_or(place.translation);
        place.rotation = self.rotation.unwrap_or(place.rotation);
        place.scale = self.scale.unwrap_or(place.scale);
    }

    /// Takes the parts of another place that this one does not have.
    ///
    /// # Arguments
    ///
    /// * `other` - Where to take them.
    pub fn or(self, other: Self) -> Self {
        Self {
            translation: self.translation.or(other.translation),
            rotation: self.rotation.or(other.rotation),
            scale: self.scale.or(other.scale),
        }
    }

    /// Goes to another place.
    ///
    /// # Arguments
    ///
    /// * `other` - Where to go.
    /// * `rest` - The place of the bone without any clip.
    /// * `weight` - 0 to stay, 1 to go all the way.
    /// * `is_whole` - Whether what `other` does not move goes back to `rest`.
    fn cover(&mut self, other: &Self, rest: &Transform, weight: f32, is_whole: bool) {
        /// Mixes one part of the place of a bone.
        ///
        /// # Arguments
        ///
        /// * `old` - The part until now, if something moved it.
        /// * `new` - The part in the new clip, if it moves it.
        /// * `rest` - The part when nothing moves the bone.
        /// * `weight` - How much the new clip counts, from 0 to 1.
        /// * `whole` - Whether what the new clip does not move goes back to its rest.
        fn part<T: Pose>(old: &mut Option<T>, new: Option<T>, rest: T, weight: f32, whole: bool) {
            let new = new.or(old.filter(|_| whole).map(|_| rest));
            if let Some(new) = new {
                *old = Some(old.unwrap_or(rest).mix(new, weight));
            }
        }
        let translation = rest.translation;
        part(
            &mut self.translation,
            other.translation,
            translation,
            weight,
            is_whole,
        );
        part(
            &mut self.rotation,
            other.rotation,
            rest.rotation,
            weight,
            is_whole,
        );
        part(&mut self.scale, other.scale, rest.scale, weight, is_whole);
    }

    /// Adds a movement. A scale that starts from nothing adds nothing.
    ///
    /// # Arguments
    ///
    /// * `start` - Where the movement starts.
    /// * `now` - Where it is.
    /// * `rest` - The place of the bone without any clip.
    /// * `weight` - The part of the movement to add, from 0 to 1.
    fn add(&mut self, start: &Self, now: &Self, rest: &Transform, weight: f32) {
        if let (Some(start), Some(now)) = (start.translation, now.translation) {
            let place = self.translation.unwrap_or(rest.translation);
            self.translation = Some(place + (now - start) * weight);
        }
        if let (Some(start), Some(now)) = (start.rotation, now.rotation) {
            let place = self.rotation.unwrap_or(rest.rotation);
            let turn = Quat::IDENTITY.mix(start.inverse() * now, weight);
            self.rotation = Some((place * turn).normalize());
        }
        if let (Some(start), Some(now)) = (start.scale, now.scale) {
            let place = self.scale.unwrap_or(rest.scale);
            let change = now / start;
            let change = if change.is_finite() {
                change
            } else {
                Vec3::ONE
            };
            self.scale = Some(place * Vec3::ONE.lerp(change, weight));
        }
    }
}

impl BlendedPose {
    /// Mixes a clip with what is already there.
    ///
    /// # Arguments
    ///
    /// * `clip` - The one that `sample` names.
    /// * `sample` - Its moment, and how to mix it.
    /// * `rest` - Gives the place of a bone that nothing moves, or `None` to leave this bone alone.
    pub fn mix(
        &mut self,
        clip: &Clip,
        sample: &ClipSample,
        rest: impl Fn(&str) -> Option<Transform>,
    ) {
        let weight = sample.weight.clamp(0.0, 1.0);
        let is_whole = sample.mix == Mix::Replace;
        let has_others = is_whole && !self.bones.is_empty();
        for track in &clip.tracks {
            let Some(rest) = rest(&track.bone) else {
                continue;
            };
            let place = self.bones.entry(track.bone.clone()).or_default();
            let now = track.at(sample.moment);
            match sample.mix {
                Mix::Add => place.add(&track.at(0.0), &now, &rest, weight),
                Mix::Cover | Mix::Replace => place.cover(&now, &rest, weight, is_whole),
            }
        }
        if !has_others {
            return;
        }
        let moved: HashSet<_> = clip.tracks.iter().map(|it| it.bone.as_str()).collect();
        for (name, place) in &mut self.bones {
            let is_moved = moved.contains(name.as_str());
            if let Some(rest) = rest(name).filter(|_| !is_moved) {
                place.cover(&PartialPlace::default(), &rest, weight, true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Moves, Track, Values};

    /// Moves a bone along X, between two places in one second.
    ///
    /// # Arguments
    ///
    /// * `bone` - The name of the bone.
    /// * `from` - Where it starts.
    /// * `to` - Where it ends.
    fn slide(bone: &str, from: f32, to: f32) -> Clip {
        let moves = Moves::Linear(vec![Vec3::X * from, Vec3::X * to]);
        let track = Track {
            bone: bone.to_owned(),
            translation: Values::new(vec![0.0, 1.0], moves),
            ..Track::default()
        };
        Clip {
            seconds: 1.0,
            tracks: vec![track],
        }
    }

    /// A clip that is played, at one second.
    ///
    /// # Arguments
    ///
    /// * `mix` - How it mixes with the others.
    /// * `weight` - How much it counts, from 0 to 1.
    fn sample(mix: Mix, weight: f32) -> ClipSample {
        ClipSample {
            clip: String::new(),
            moment: 1.0,
            weight,
            mix,
            below: String::new(),
        }
    }

    /// Where a bone is along X.
    ///
    /// # Arguments
    ///
    /// * `pose` - The places of the bones.
    /// * `bone` - The name of the bone.
    fn x(pose: &BlendedPose, bone: &str) -> f32 {
        pose.bones[bone].translation.unwrap().x
    }

    /// A bone that only the new clip moves starts from its rest. What a clip that
    /// replaces does not move goes back to it.
    #[test]
    fn a_clip_replaces_covers_or_adds() {
        let rest = |_: &str| Some(Transform::at(Vec3::X));
        let mut start = BlendedPose::default();
        start.mix(&slide("arm", 0.0, 4.0), &sample(Mix::Replace, 1.0), rest);
        assert_eq!(x(&start, "arm"), 4.0);

        let mixed = |clip: Clip, mix: Mix| {
            let mut pose = start.clone();
            pose.mix(&clip, &sample(mix, 0.5), rest);
            pose
        };
        assert_eq!(x(&mixed(slide("arm", 6.0, 8.0), Mix::Cover), "arm"), 6.0);
        assert_eq!(x(&mixed(slide("arm", 6.0, 8.0), Mix::Add), "arm"), 5.0);
        let covered = mixed(slide("leg", 0.0, 3.0), Mix::Cover);
        assert_eq!([x(&covered, "arm"), x(&covered, "leg")], [4.0, 2.0]);
        let replaced = mixed(slide("leg", 0.0, 3.0), Mix::Replace);
        assert_eq!([x(&replaced, "arm"), x(&replaced, "leg")], [2.5, 2.0]);
        assert_eq!(replaced.bones["arm"].rotation, None);
    }

    #[test]
    fn a_bone_can_be_left_out() {
        let mut pose = BlendedPose::default();
        pose.mix(&slide("arm", 0.0, 4.0), &sample(Mix::Cover, 1.0), |_| None);
        assert!(pose.bones.is_empty());
    }
}
