//! What the user and AIs can do to the keys of the curves.

use crate::edit::{Edit, KeyChange, scale};
use crate::menus::interpolations;
use crate::session::{KeySet, Session};
use crate::shown::factor_of;
use animation_types::{Curve, Easing, Handle, HandleKind, Key, Target, read};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook, WorldView,
};
use engine_api::ecs::{Component, Entity};
use glam::{Vec2, vec2};
use std::collections::BTreeSet;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    let interpolation = || {
        FieldLook::new("interpolation", "Interpolation").choices(|world, _| {
            let all = interpolations(world).into_iter();
            all.map(|(id, label, _)| (id.to_owned(), tr(label).to_owned()))
                .collect()
        })
    };
    let keys = FieldLook::new("keys", "Keys").field(interpolation());
    let curves = FieldLook::new("curves", "Curves").field(keys);
    registrar.action(ActionLook::<SetKeys>::new("Set keys").field(curves));
    registrar.action(ActionLook::<ChangeKeys>::new("Change keys").field(interpolation()));
    registrar.action(ActionLook::<DeleteKeys>::new("Delete keys"));
    registrar.action(ActionLook::<MoveKeys>::new("Move keys"));
    registrar.action(ActionLook::<ScaleKeys>::new("Scale keys"));
    registrar.action(ActionLook::<MoveHandle>::new("Move a handle"));
}

/// Some keys of a curve.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct CurveKeys {
    /// What is animated.
    pub object: Entity,
    /// The curve, by the number that it moves.
    pub curve: Target,
    /// The positions of the keys on the curve, from 0, or all of them if there is none.
    #[reflect(default)]
    pub keys: Vec<usize>,
}

impl CurveKeys {
    /// The same keys, for an action.
    ///
    /// # Arguments
    ///
    /// * `keys` - Those that a panel knows.
    pub fn list(keys: &KeySet) -> Vec<Self> {
        let keys = keys.iter().map(|(object, curve, keys)| Self {
            object,
            curve: curve.clone(),
            keys: keys.iter().copied().collect(),
        });
        keys.collect()
    }
}

/// Keys to add to a curve.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct NewKeys {
    /// What is animated.
    pub object: Entity,
    /// The number that they move. The curve is added if there is none.
    pub curve: Target,
    /// They replace those of the same frames.
    pub keys: Vec<NewKey>,
}

/// A key to add. What is not given is the same as on the key before.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct NewKey {
    /// When, counted in frames.
    pub frame: f32,
    /// The number at that time, as the component keeps it: in radians for an angle.
    pub value: f32,
    /// How the curve goes to the next key, such as `constant`, `linear` or `bezier`.
    pub interpolation: Option<String>,
    /// Where the curve is slow or fast, for interpolations with an easing.
    pub easing: Option<Easing>,
    /// What bends the curve before the key.
    pub left: Option<Handle>,
    /// What bends the curve after the key.
    pub right: Option<Handle>,
}

impl From<Key> for NewKey {
    fn from(key: Key) -> Self {
        Self {
            frame: key.frame,
            value: key.value,
            interpolation: Some(key.interpolation),
            easing: Some(key.easing),
            left: Some(key.left),
            right: Some(key.right),
        }
    }
}

impl NewKey {
    /// Puts it on a curve.
    ///
    /// # Arguments
    ///
    /// * `curve` - The curve.
    fn add_to(&self, curve: &mut Curve) {
        let index = curve.insert(self.frame, self.value);
        let key = &mut curve.keys[index];
        if let Some(interpolation) = &self.interpolation {
            key.interpolation.clone_from(interpolation);
        }
        key.easing = self.easing.unwrap_or(key.easing);
        key.left = self.left.unwrap_or(key.left);
        key.right = self.right.unwrap_or(key.right);
    }
}

/// Animates objects with exact values: adds keys to curves, or replaces those that are there. An
/// object without any animation gets one. To key the values that objects have now, use
/// `animation.insert`.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.set_keys")]
pub struct SetKeys {
    /// What to add, by curve.
    pub curves: Vec<NewKeys>,
}

impl Action for SetKeys {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let is_empty = self.curves.iter().all(|it| it.keys.is_empty());
        if is_empty {
            return Err(ActionError::new(tr("There are no keys to add")));
        }
        self.curves
            .iter()
            .try_for_each(|it| check_property(ctx.world, it.object, &it.curve))
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let mut edit = Edit::default();
        for new in &self.curves {
            edit.load(ctx.world, new.object);
            let curves = edit.curves.entry(new.object).or_default();
            let curve = curves.get_or_add(&new.curve);
            if curve.is_locked {
                continue;
            }
            new.keys.iter().for_each(|key| key.add_to(curve));
            curve.update();
            let added = new.keys.iter().filter_map(|key| curve.key_at(key.frame));
            let added: BTreeSet<_> = added.collect();
            edit.keys.set(new.object, &new.curve, added);
        }
        edit.run(ctx, tr("Insert keys"));
        Ok(())
    }
}

/// Changes keys together. What is not given stays as it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.change_keys")]
pub struct ChangeKeys {
    /// Those to change, or the selected ones if there is none.
    pub keys: Vec<CurveKeys>,
    /// Where they go, counted in frames. Keys of a curve cannot share a frame.
    pub frame: Option<f32>,
    /// Their number, as the component keeps it: in radians for an angle.
    pub value: Option<f32>,
    /// How the curve goes to the next key, such as `constant`, `linear` or `bezier`.
    pub interpolation: Option<String>,
    /// Where the curve is slow or fast, for interpolations with an easing.
    pub easing: Option<Easing>,
    /// How the handle before the key moves.
    pub left: Option<HandleKind>,
    /// How the handle after the key moves.
    pub right: Option<HandleKind>,
}

impl ChangeKeys {
    /// Adds a change that a panel asks for.
    ///
    /// # Arguments
    ///
    /// * `change` - The change.
    pub fn with(mut self, change: KeyChange) -> Self {
        match change {
            KeyChange::Interpolation(id) => self.interpolation = Some(id),
            KeyChange::Easing(easing) => self.easing = Some(easing),
            KeyChange::Handles(kind) => (self.left, self.right) = (Some(kind), Some(kind)),
            KeyChange::Handle(true, kind) => self.right = Some(kind),
            KeyChange::Handle(false, kind) => self.left = Some(kind),
        }
        self
    }

    /// Changes one of them.
    ///
    /// # Arguments
    ///
    /// * `key` - The key.
    fn apply(&self, key: &mut Key) {
        key.frame = self.frame.unwrap_or(key.frame);
        key.value = self.value.unwrap_or(key.value);
        if let Some(interpolation) = &self.interpolation {
            key.interpolation.clone_from(interpolation);
        }
        key.easing = self.easing.unwrap_or(key.easing);
        key.left.kind = self.left.unwrap_or(key.left.kind);
        key.right.kind = self.right.unwrap_or(key.right.kind);
    }
}

impl Action for ChangeKeys {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        chosen(ctx, &self.keys).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        change(ctx, &self.keys, "Change keys", |_, curve, keys| {
            curve.change(keys, |_, key| self.apply(key))
        })
    }
}

/// Removes keys. An object without any key is not animated anymore.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.delete_keys")]
pub struct DeleteKeys {
    /// Those to remove, or the selected ones if there is none.
    pub keys: Vec<CurveKeys>,
}

impl Action for DeleteKeys {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        chosen(ctx, &self.keys).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        change(ctx, &self.keys, "Delete keys", |_, curve, keys| {
            curve.remove(keys);
            BTreeSet::new()
        })
    }
}

/// Moves keys in time, and changes their values by the same amount.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.move_keys")]
pub struct MoveKeys {
    /// Those to move, or the selected ones if there is none.
    pub keys: Vec<CurveKeys>,
    /// How far, in frames. It goes back below 0.
    pub frames: f32,
    /// What to add to their values, in degrees for angles.
    pub value: f32,
    /// Moves copies, and leaves the keys where they are.
    pub is_copy: bool,
}

impl Action for MoveKeys {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        chosen(ctx, &self.keys).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let label = match self.is_copy {
            true => "Duplicate keys",
            false => "Move keys",
        };
        change(ctx, &self.keys, label, |factor, curve, keys| {
            let move_key = |key: &mut Key| {
                key.frame += self.frames;
                key.value += self.value / factor;
            };
            if !self.is_copy {
                return curve.change(keys, |_, key| move_key(key));
            }
            let copies = keys.iter().filter_map(|index| curve.keys.get(*index));
            let mut copies: Vec<_> = copies.cloned().collect();
            copies.iter_mut().for_each(move_key);
            curve.merge(copies)
        })
    }
}

/// Moves keys away from a point of time and value, or closer to it. A factor of -1 turns them
/// around.
#[derive(Component, Reflect, Clone, Debug)]
#[component(id = "animation.scale_keys")]
pub struct ScaleKeys {
    /// Those to scale, or the selected ones if there is none.
    pub keys: Vec<CurveKeys>,
    /// The frame that does not move, then the value, in degrees for angles.
    pub center: Vec2,
    /// What multiplies the distance in time, then the one in value.
    pub by: Vec2,
    /// Puts them back on whole frames.
    pub rounds_frames: bool,
}

impl Default for ScaleKeys {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            center: Vec2::ZERO,
            by: Vec2::ONE,
            rounds_frames: false,
        }
    }
}

impl Action for ScaleKeys {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        chosen(ctx, &self.keys).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        change(ctx, &self.keys, "Scale keys", |factor, curve, keys| {
            let center = self.center / vec2(1.0, factor);
            curve.change(keys, |_, key| {
                scale(key, center, self.by);
                if self.rounds_frames {
                    key.frame = key.frame.round();
                }
            })
        })
    }
}

/// Bends a curve around a key.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.move_handle")]
pub struct MoveHandle {
    /// A single key, or the selected one if there is none.
    pub keys: Vec<CurveKeys>,
    /// The handle after the key, or else the one before.
    pub is_right: bool,
    /// From the key to the end of the handle: in frames, then in value, in degrees for angles.
    pub offset: Vec2,
}

impl Action for MoveHandle {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        chosen(ctx, &self.keys).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let mut selected = ctx.session.get_or_default::<Session>().keys.clone();
        change(ctx, &self.keys, "Move a handle", |factor, curve, keys| {
            let offset = self.offset / vec2(1.0, factor);
            for index in keys {
                curve.keys[*index].move_handle(self.is_right, offset);
            }
            curve.update();
            keys.clone()
        })?;
        let session = ctx.session.get_or_default::<Session>();
        selected.merge(&session.keys);
        session.select(selected);
        Ok(())
    }
}

/// Refuses to animate what an object does not have.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - The object.
/// * `target` - What to animate.
///
/// # Errors
///
/// Fails if the object is not there anymore, or without this property.
pub fn check_property(
    world: WorldView,
    object: Entity,
    target: &Target,
) -> Result<(), ActionError> {
    if !world.is_alive(object) {
        return Err(ActionError::new(tr("The object is not there anymore")));
    }
    let is_there = world
        .components_of(object)
        .contains(&target.component.as_str());
    if !is_there {
        return Err(ActionError::new(tr_with(
            "The object has no `{component}`",
            &[("component", &target.component)],
        )));
    }
    let mut found = None;
    world.inspect(object, &target.component, |component| {
        found = read(component, &target.property);
    });
    let count = found.map_or(0, |channels| channels.values.len());
    if (target.channel as usize) < count {
        return Ok(());
    }
    Err(ActionError::new(tr_with(
        "There is no number {channel} in `{property}` of `{component}`",
        &[
            ("channel", &target.channel),
            ("property", &target.property),
            ("component", &target.component),
        ],
    )))
}

/// The keys to work on, that are all there. Those of locked curves are left out.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `given` - Those of the settings, or none for the selected ones.
fn chosen(ctx: &ActionContext, given: &[CurveKeys]) -> Result<KeySet, ActionError> {
    let selected = ctx.session.get::<Session>().map(|session| &session.keys);
    let mut keys = KeySet::default();
    match given.is_empty() {
        true => keys = selected.cloned().unwrap_or_default(),
        false => given
            .iter()
            .try_for_each(|it| add_given(ctx, it, &mut keys))?,
    }
    let edit = Edit::of_keys(ctx.world, &keys);
    let curve = |object: Entity, target: &Target| edit.curves.get(&object)?.get(target);
    keys.map(|object, target, keys| {
        let count = curve(object, target).map_or(0, |curve| curve.keys.len());
        keys.range(..count).copied().collect()
    });
    if keys.is_empty() {
        return Err(ActionError::new(tr("No key is selected")));
    }
    keys.retain(|object, target| curve(object, target).is_some_and(|curve| !curve.is_locked));
    match keys.is_empty() {
        true => Err(ActionError::new(tr("These curves are locked"))),
        false => Ok(keys),
    }
}

/// Adds keys of the settings, once it is sure that they exist.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `given` - Keys of a curve.
/// * `keys` - Where to add them.
fn add_given(ctx: &ActionContext, given: &CurveKeys, keys: &mut KeySet) -> Result<(), ActionError> {
    let mut edit = Edit::default();
    edit.load(ctx.world, given.object);
    let curves = edit.curves.get(&given.object);
    let curve = curves.and_then(|curves| curves.get(&given.curve));
    let curve = curve.ok_or_else(|| ActionError::new(tr("This curve does not exist")))?;
    let count = curve.keys.len();
    if given.keys.iter().any(|key| *key >= count) {
        let text = tr_with("The curve only has {count} keys", &[("count", &count)]);
        return Err(ActionError::new(text));
    }
    let chosen = match given.keys.is_empty() {
        true => (0..count).collect(),
        false => given.keys.iter().copied().collect(),
    };
    keys.set(given.object, &given.curve, chosen);
    Ok(())
}

/// Changes the keys of an action. They stay selected with the others. A curve that loses all of
/// them goes away.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `given` - Those of the settings.
/// * `label` - What the user reads, in English.
/// * `change` - Changes a curve, from how much larger the user reads its values and the positions
///   of the keys. Returns the new positions.
fn change(
    ctx: &mut ActionContext,
    given: &[CurveKeys],
    label: &'static str,
    mut change: impl FnMut(f32, &mut Curve, &BTreeSet<usize>) -> BTreeSet<usize>,
) -> Result<(), ActionError> {
    let keys = chosen(ctx, given)?;
    let mut edit = Edit::of_keys(ctx.world, &keys);
    let (world, looks) = (ctx.world, ctx.looks);
    edit.each(|object, curve, keys| {
        let factor = factor_of(world, looks, object, &curve.target);
        change(factor, curve, keys)
    });
    for (object, target, _) in keys.iter() {
        if let Some(curves) = edit.curves.get_mut(&object) {
            curves
                .0
                .retain(|curve| curve.target != *target || !curve.keys.is_empty());
        }
    }
    let mut others = ctx.session.get_or_default::<Session>().keys.clone();
    others.retain(|object, target| keys.of(object, target).is_none());
    edit.keys.merge(&others);
    edit.run(ctx, tr(label));
    Ok(())
}
