//! What the panels of the animation share, until the editor is closed.

use animation_types::{Curve, Curves, Key, Target};
use editor_api::egui::Id;
use engine_api::ecs::{Entity, Resource};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Resource)]
#[resource(id = "animation_editor.session")]
pub struct Session {
    /// The moment to show.
    pub frame: f32,
    pub is_playing: bool,
    /// An action just started it, maybe before any panel is drawn.
    pub is_play_asked: bool,
    /// The last time that a panel was drawn, counted by egui.
    pub pass: u64,
    /// The selected keys. See [`Session::select`].
    pub keys: KeySet,
    /// A panel chose them for what it just did to the curves.
    is_fresh: bool,
    /// Where the selected keys were at the last frame.
    seen: BTreeMap<Entity, BTreeMap<Target, Seen>>,
    /// The selected curves.
    pub curves: CurveSet,
    /// Those that the graph leaves out.
    pub hidden: CurveSet,
    /// Lines of the lists whose content is not shown.
    pub folded: HashSet<Id>,
    /// Lists every animated object, and not only the selected ones.
    pub shows_all: bool,
    /// What the user changes gets keys.
    pub records: bool,
    /// The last pass where a panel was moving keys.
    moved: Option<u64>,
    pub copied: Vec<Copied>,
}

#[derive(Debug)]
struct Seen {
    /// Of all the keys of the curve.
    frames: Vec<f32>,
    /// Positions of the selected ones.
    chosen: BTreeSet<usize>,
}

impl Seen {
    /// Finds the selected keys again in a curve that something else changed, such as an
    /// undo.
    ///
    /// With as many keys as before, some only moved: the selected ones are those that
    /// are not where the others still are.
    ///
    /// # Arguments
    ///
    /// * `curve` - The curve now.
    fn follow(&self, curve: &Curve) -> BTreeSet<usize> {
        let frames = curve.keys.iter().map(|key| key.frame);
        if frames.clone().eq(self.frames.iter().copied()) {
            return self.chosen.clone();
        }
        let is_moved = curve.keys.len() == self.frames.len();
        let was = |frame: f32, is_chosen: bool| {
            let mut known = self.frames.iter().enumerate();
            known.any(|(index, it)| *it == frame && self.chosen.contains(&index) == is_chosen)
        };
        let is_same = |frame: f32| match is_moved {
            true => !was(frame, false),
            false => was(frame, true),
        };
        let same = frames.enumerate().filter(|(_, frame)| is_same(*frame));
        same.map(|(index, _)| index).collect()
    }
}

/// A key to paste.
#[derive(Clone, Debug, PartialEq)]
pub struct Copied {
    pub entity: Entity,
    pub target: Target,
    pub key: Key,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            frame: 1.0,
            is_playing: false,
            is_play_asked: false,
            pass: 0,
            keys: KeySet::default(),
            is_fresh: false,
            seen: BTreeMap::new(),
            curves: CurveSet::default(),
            hidden: CurveSet::default(),
            folded: HashSet::new(),
            shows_all: false,
            records: false,
            moved: None,
            copied: Vec::new(),
        }
    }
}

/// Curves of any entity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CurveSet(BTreeMap<Entity, BTreeSet<Target>>);

impl CurveSet {
    /// Whether there is no curve.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether a curve is there.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has the curve.
    /// * `target` - The curve.
    pub fn contains(&self, entity: Entity, target: &Target) -> bool {
        let targets = self.0.get(&entity);
        targets.is_some_and(|targets| targets.contains(target))
    }

    /// Adds a curve, or removes it.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has the curve.
    /// * `target` - The curve.
    /// * `is_in` - Whether to add it.
    pub fn set(&mut self, entity: Entity, target: &Target, is_in: bool) {
        let targets = self.0.entry(entity).or_default();
        match is_in {
            true => _ = targets.insert(target.clone()),
            false => _ = targets.remove(target),
        }
        if targets.is_empty() {
            self.0.remove(&entity);
        }
    }

    /// The only one that is there.
    pub fn single(&self) -> Option<(Entity, &Target)> {
        let mut all = self.iter();
        all.next().filter(|_| all.next().is_none())
    }

    /// The curves, with the entities that have them.
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &Target)> {
        let entities = self.0.iter();
        entities.flat_map(|(entity, targets)| targets.iter().map(|target| (*entity, target)))
    }

    /// Forgets those that are not there anymore.
    ///
    /// # Arguments
    ///
    /// * `is_there` - Whether a curve still exists.
    pub fn keep(&mut self, is_there: impl Fn(Entity, &Target) -> bool) {
        self.0.retain(|entity, targets| {
            targets.retain(|target| is_there(*entity, target));
            !targets.is_empty()
        });
    }
}

/// Keys of any curve, by position.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeySet(BTreeMap<Entity, BTreeMap<Target, BTreeSet<usize>>>);

impl KeySet {
    /// Whether there is no key.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The positions of the keys of a curve. `None` if it has none here.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has the curve.
    /// * `target` - The curve.
    pub fn of(&self, entity: Entity, target: &Target) -> Option<&BTreeSet<usize>> {
        self.0.get(&entity)?.get(target)
    }

    /// Whether a key is there.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has the curve.
    /// * `target` - The curve.
    /// * `index` - The position of the key in the curve.
    pub fn contains(&self, entity: Entity, target: &Target, index: usize) -> bool {
        let keys = self.of(entity, target);
        keys.is_some_and(|keys| keys.contains(&index))
    }

    /// Adds a key.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has the curve.
    /// * `target` - The curve.
    /// * `index` - The position of the key in the curve.
    pub fn add(&mut self, entity: Entity, target: &Target, index: usize) {
        let targets = self.0.entry(entity).or_default();
        targets.entry(target.clone()).or_default().insert(index);
    }

    /// Removes a key.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has the curve.
    /// * `target` - The curve.
    /// * `index` - The position of the key in the curve.
    pub fn remove(&mut self, entity: Entity, target: &Target, index: usize) {
        if let Some(keys) = self.0.get_mut(&entity).and_then(|it| it.get_mut(target)) {
            keys.remove(&index);
        }
        self.clean();
    }

    /// Replaces the keys of a curve.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity that has the curve.
    /// * `target` - The curve.
    /// * `keys` - Their positions.
    pub fn set(&mut self, entity: Entity, target: &Target, keys: BTreeSet<usize>) {
        let targets = self.0.entry(entity).or_default();
        targets.insert(target.clone(), keys);
        self.clean();
    }

    /// Adds the keys of another set.
    ///
    /// # Arguments
    ///
    /// * `other` - The other set.
    pub fn merge(&mut self, other: &Self) {
        for (entity, target, keys) in other.iter() {
            let targets = self.0.entry(entity).or_default();
            targets.entry(target.clone()).or_default().extend(keys);
        }
    }

    /// Forgets every key.
    pub fn clear(&mut self) {
        self.0.clear();
    }

    /// The entities that have some of the keys.
    pub fn entities(&self) -> impl Iterator<Item = Entity> {
        self.0.keys().copied()
    }

    /// The curves that have some of the keys, with their entities and the positions.
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &Target, &BTreeSet<usize>)> {
        let entities = self.0.iter();
        entities.flat_map(|(entity, targets)| {
            let targets = targets.iter();
            targets.map(|(target, keys)| (*entity, target, keys))
        })
    }

    /// Replaces the keys of each curve.
    ///
    /// # Arguments
    ///
    /// * `change` - Gives the new positions of the keys of a curve.
    pub fn map(&mut self, change: impl Fn(Entity, &Target, &BTreeSet<usize>) -> BTreeSet<usize>) {
        for (entity, targets) in &mut self.0 {
            for (target, keys) in targets {
                *keys = change(*entity, target, keys);
            }
        }
        self.clean();
    }

    /// Only leaves the keys of some curves.
    ///
    /// # Arguments
    ///
    /// * `is_kept` - Whether the keys of a curve stay.
    pub fn retain(&mut self, is_kept: impl Fn(Entity, &Target) -> bool) {
        for (entity, targets) in &mut self.0 {
            targets.retain(|target, _| is_kept(*entity, target));
        }
        self.clean();
    }

    fn clean(&mut self) {
        self.0.retain(|_, targets| {
            targets.retain(|_, keys| !keys.is_empty());
            !targets.is_empty()
        });
    }
}

impl Session {
    /// Selects keys by their position once the current change is done.
    ///
    /// # Arguments
    ///
    /// * `keys` - The keys.
    pub fn select(&mut self, keys: KeySet) {
        self.keys = keys;
        self.is_fresh = true;
    }

    /// Tells the other panels that keys are being moved, at each frame.
    ///
    /// # Arguments
    ///
    /// * `is_moving` - Whether they still are.
    pub fn moves(&mut self, is_moving: bool) {
        self.moved = is_moving.then_some(self.pass);
    }

    /// Nothing else can change the curves for now. A panel that is not drawn anymore does not
    /// count.
    pub fn is_moving(&self) -> bool {
        self.moved.is_some_and(|pass| pass + 1 >= self.pass)
    }

    /// The frame where new keys go: the whole one that the user reads while it plays, or else
    /// exactly the current one.
    pub fn key_frame(&self) -> f32 {
        match self.is_playing {
            true => self.frame.floor(),
            false => self.frame,
        }
    }

    /// Stops the animation where it is.
    ///
    /// It goes back to the whole frame that the user reads. Nobody wants keys between
    /// two frames.
    pub fn stop(&mut self) {
        if std::mem::take(&mut self.is_playing) {
            self.frame = self.frame.floor();
        }
    }

    /// Plays the animation, or stops it.
    pub fn toggle_play(&mut self) {
        match self.is_playing {
            true => self.stop(),
            false => self.is_playing = true,
        }
    }

    /// Moves the playhead to a frame, even between two, and stops the animation.
    ///
    /// # Arguments
    ///
    /// * `frame` - Where to go. Nothing moves if it is not a finite number.
    pub fn go_to(&mut self, frame: f32) {
        self.is_playing = false;
        if frame.is_finite() {
            self.frame = frame;
        }
    }

    /// Follows what an undo did, and forgets what is not listed anymore. It is called
    /// once for each frame of the window.
    ///
    /// # Arguments
    ///
    /// * `listed` - The curves of the entities that the panels list.
    pub fn keep(&mut self, listed: &BTreeMap<Entity, &Curves>) {
        let curve = |entity: Entity, target: &Target| listed.get(&entity)?.get(target);
        let is_fresh = std::mem::take(&mut self.is_fresh);
        let seen = std::mem::take(&mut self.seen);
        self.keys.map(|entity, target, keys| {
            let Some(curve) = curve(entity, target) else {
                return BTreeSet::new();
            };
            let seen = seen.get(&entity).and_then(|it| it.get(target));
            match seen.filter(|_| !is_fresh) {
                Some(seen) if seen.chosen == *keys => seen.follow(curve),
                _ => {
                    let keys = keys.iter().copied();
                    keys.filter(|index| *index < curve.keys.len()).collect()
                }
            }
        });
        for (entity, target, keys) in self.keys.iter() {
            if let Some(curve) = curve(entity, target) {
                let seen = Seen {
                    frames: curve.keys.iter().map(|key| key.frame).collect(),
                    chosen: keys.clone(),
                };
                let targets = self.seen.entry(entity).or_default();
                targets.insert(target.clone(), seen);
            }
        }
        self.curves
            .keep(|entity, target| curve(entity, target).is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::World;

    /// The first undo removes the selected key, and its position is now the one of
    /// another. A panel that adds a key knows which one it selects. At last, the
    /// selected key goes back before the other one.
    #[test]
    fn the_same_keys_stay_selected_when_others_leave() {
        let entity = World::default().spawn(()).unwrap();
        let target = Target::default();
        let with = |frames: &[f32]| {
            let mut curve = Curve::new(target.clone());
            for frame in frames {
                curve.insert(*frame, 0.0);
            }
            Curves(vec![curve])
        };
        let mut session = Session::default();
        let selected = |session: &Session| session.keys.of(entity, &target).cloned();

        let both = with(&[1.0, 50.0, 100.0]);
        session.keys.add(entity, &target, 1);
        session.keep(&BTreeMap::from([(entity, &both)]));
        assert_eq!(selected(&session), Some(BTreeSet::from([1])));
        let ends = with(&[1.0, 100.0]);
        session.keep(&BTreeMap::from([(entity, &ends)]));
        assert_eq!(selected(&session), None);

        session.keys.add(entity, &target, 1);
        session.keep(&BTreeMap::from([(entity, &ends)]));
        session.keep(&BTreeMap::from([(entity, &both)]));
        assert_eq!(selected(&session), Some(BTreeSet::from([2])));
        let mut keys = KeySet::default();
        keys.add(entity, &target, 1);
        session.select(keys);
        session.keep(&BTreeMap::from([(entity, &ends)]));
        assert_eq!(selected(&session), Some(BTreeSet::from([1])));
        session.keep(&BTreeMap::from([(entity, &with(&[0.5, 1.0]))]));
        assert_eq!(selected(&session), Some(BTreeSet::from([0])));
        session.keep(&BTreeMap::new());
        assert!(session.keys.is_empty());
    }

    #[test]
    fn stopping_shows_a_whole_frame() {
        let mut session = Session::default();
        session.toggle_play();
        session.frame = 37.4;
        session.toggle_play();
        assert_eq!((session.is_playing, session.frame), (false, 37.0));
    }

    #[test]
    fn the_playhead_never_goes_infinitely_far() {
        let mut session = Session::default();
        session.go_to(12.0);
        for frame in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            session.go_to(frame);
            assert_eq!(session.frame, 12.0);
        }
    }
}
