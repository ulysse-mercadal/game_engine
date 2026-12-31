use crate::handles::{self, Handle, HandleKind};
use crate::{AppliedModifier, BEZIER, Easing};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use glam::Vec2;
use std::collections::{BTreeMap, BTreeSet};

/// The number that a curve drives, on the entity that has the curve.
#[derive(Reflect, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[reflect(Default)]
pub struct Target {
    /// Id of the component.
    pub component: String,
    /// Path of the field in the component, such as `shadows.softness`.
    pub property: String,
    /// Among the numbers of the field: 1 is Y in a position. See [`Channels`](crate::Channels).
    pub channel: u32,
}

/// A value that changes as frames go by.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct Curve {
    pub target: Target,
    /// Sorted by frame, with a single one for each.
    pub keys: Vec<Key>,
    /// Outside of the keys.
    pub extrapolation: Extrapolation,
    /// In the order in which they apply.
    pub modifiers: Vec<AppliedModifier>,
    /// It has no effect for now.
    pub is_muted: bool,
    /// The editor does not change it.
    pub is_locked: bool,
}

#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
pub struct Key {
    pub frame: f32,
    pub value: f32,
    /// Id of the [`Interpolation`](crate::Interpolation) until the next key.
    pub interpolation: String,
    pub easing: Easing,
    pub left: Handle,
    pub right: Handle,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum Extrapolation {
    /// Keeps the value of the last key.
    #[default]
    Constant,
    /// Goes on in the same direction.
    Linear,
}

impl Default for Key {
    fn default() -> Self {
        Self::new(0.0, 0.0)
    }
}

impl Key {
    /// A smooth key whose handles place themselves.
    ///
    /// # Arguments
    ///
    /// * `frame` - When it is.
    /// * `value` - The value at this moment.
    pub fn new(frame: f32, value: f32) -> Self {
        Self {
            frame,
            value,
            interpolation: BEZIER.to_owned(),
            easing: Easing::Auto,
            left: Handle::default(),
            right: Handle::default(),
        }
    }

    /// The frame and the value.
    pub fn point(&self) -> Vec2 {
        Vec2::new(self.frame, self.value)
    }

    /// Moves a handle as the user does. The other one may follow. If it placed itself
    /// until now, it becomes aligned, or it would undo the change. The moved one becomes free
    /// instead if the other one does not follow.
    ///
    /// # Arguments
    ///
    /// * `is_right` - Whether it is the handle on the right.
    /// * `offset` - Where it goes, from the key. It stays on its side.
    pub fn move_handle(&mut self, is_right: bool, offset: Vec2) {
        let (moved, other) = match is_right {
            true => (&mut self.right, &mut self.left),
            false => (&mut self.left, &mut self.right),
        };
        let other_stays = matches!(other.kind, HandleKind::Free | HandleKind::Vector);
        moved.kind = match moved.kind {
            HandleKind::Auto | HandleKind::AutoClamped if other_stays => HandleKind::Free,
            kind => kind.once_moved(),
        };
        moved.offset = match is_right {
            true => offset.with_x(offset.x.max(0.0)),
            false => offset.with_x(offset.x.min(0.0)),
        };
        other.kind = match other.kind {
            HandleKind::Auto | HandleKind::AutoClamped => HandleKind::Aligned,
            kind => kind,
        };
        if other.kind == HandleKind::Aligned {
            other.offset = handles::opposite(moved.offset, other.offset);
        }
    }
}

/// Keys that are closer than that are at the same frame.
const SAME_FRAME: f32 = 0.01;

impl Curve {
    /// A curve without keys.
    ///
    /// # Arguments
    ///
    /// * `target` - The number that it drives.
    pub fn new(target: Target) -> Self {
        Self {
            target,
            ..Self::default()
        }
    }

    /// The position of the key at a frame, if there is one.
    ///
    /// # Arguments
    ///
    /// * `frame` - The frame.
    pub fn key_at(&self, frame: f32) -> Option<usize> {
        let is_there = |key: &Key| (key.frame - frame).abs() < SAME_FRAME;
        self.keys.iter().position(is_there)
    }

    /// Adds a key, or changes the value of the one that is there. A new one goes on like the
    /// one before. Returns its position.
    ///
    /// # Arguments
    ///
    /// * `frame` - When the key is.
    /// * `value` - The value at this moment.
    pub fn insert(&mut self, frame: f32, value: f32) -> usize {
        let index = self.key_at(frame).unwrap_or_else(|| {
            let index = self.keys.partition_point(|key| key.frame < frame);
            let neighbor = index
                .checked_sub(1)
                .map_or(self.keys.first(), |it| self.keys.get(it));
            let mut key = Key::new(frame, value);
            if let Some(neighbor) = neighbor {
                key.interpolation.clone_from(&neighbor.interpolation);
                key.easing = neighbor.easing;
            }
            self.keys.insert(index, key);
            index
        });
        self.keys[index].value = value;
        self.update();
        index
    }

    /// Removes the keys at these positions.
    ///
    /// # Arguments
    ///
    /// * `keys` - The positions of the keys.
    pub fn remove(&mut self, keys: &BTreeSet<usize>) {
        let mut index = 0;
        self.keys.retain(|_| {
            index += 1;
            !keys.contains(&(index - 1))
        });
        self.update();
    }

    /// Changes keys, which can go anywhere: past others, or over them, which removes
    /// those that did not move. If several changed keys end up at the same frame, only
    /// the last one stays. One that gets a frame or a value that is not finite is
    /// removed. Returns the new positions of those that are left.
    ///
    /// # Arguments
    ///
    /// * `keys` - The positions of the keys to change.
    /// * `change` - Changes a key. It also gets its old position.
    pub fn change(
        &mut self,
        keys: &BTreeSet<usize>,
        mut change: impl FnMut(usize, &mut Key),
    ) -> BTreeSet<usize> {
        for (index, key) in self.keys.iter_mut().enumerate() {
            if keys.contains(&index) {
                change(index, key);
            }
        }
        let all = std::mem::take(&mut self.keys).into_iter().enumerate();
        let all = all.map(|(index, key)| (key, keys.contains(&index)));
        self.arrange(all.collect())
    }

    /// Adds keys over those that are there, which removes the old ones at the same
    /// frames. If several added keys are at the same frame, only the last one stays.
    /// Those whose frame or value is not finite are left out. Returns the positions of
    /// the added ones that are left.
    ///
    /// # Arguments
    ///
    /// * `added` - The keys to add.
    pub fn merge(&mut self, added: impl IntoIterator<Item = Key>) -> BTreeSet<usize> {
        let old = std::mem::take(&mut self.keys).into_iter();
        let added = added.into_iter().map(|key| (key, true));
        self.arrange(old.map(|key| (key, false)).chain(added).collect())
    }

    /// Sorts the keys, with a single one for each frame: the last chosen one, if there
    /// is one. Those whose frame or value is not finite are removed. Returns the
    /// positions of the chosen ones.
    ///
    /// # Arguments
    ///
    /// * `keys` - The keys, each with whether it is chosen.
    fn arrange(&mut self, mut keys: Vec<(Key, bool)>) -> BTreeSet<usize> {
        keys.retain(|(key, _)| key.frame.is_finite() && key.value.is_finite());
        keys.sort_by(|(a, _), (b, _)| a.frame.total_cmp(&b.frame));
        let mut kept: Vec<(Key, bool)> = Vec::with_capacity(keys.len());
        for (key, is_chosen) in keys {
            match kept.last_mut() {
                Some(last) if key.frame - last.0.frame < SAME_FRAME => {
                    if is_chosen || !last.1 {
                        *last = (key, is_chosen);
                    }
                }
                _ => kept.push((key, is_chosen)),
            }
        }
        let chosen = kept.iter().enumerate();
        let chosen = chosen.filter_map(|(index, (_, is_chosen))| is_chosen.then_some(index));
        let chosen = chosen.collect();
        self.keys = kept.into_iter().map(|(key, _)| key).collect();
        self.update();
        chosen
    }

    /// Computes the handles again, after keys or the extrapolation were changed directly.
    pub fn update(&mut self) {
        let goes_on = self.extrapolation == Extrapolation::Linear;
        handles::update(&mut self.keys, goes_on);
    }

    /// The first and the last key.
    pub fn ends(&self) -> Option<[Vec2; 2]> {
        Some([self.keys.first()?.point(), self.keys.last()?.point()])
    }

    /// Adds a modifier after the others, with its default settings.
    ///
    /// # Arguments
    ///
    /// * `kind` - The id of its kind.
    pub fn add_modifier(&mut self, kind: &str) {
        self.modifiers.push(AppliedModifier {
            kind: kind.to_owned(),
            is_on: true,
            settings: BTreeMap::new(),
        });
    }
}
