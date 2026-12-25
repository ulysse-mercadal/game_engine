//! What the user and AIs can do to whole curves, and to how long the animation lasts.

use crate::curve_panel::known_modifiers;
use crate::edit::Edit;
use crate::session::{CurveSet, Session};
use crate::timeline;
use animation_types::{Curve, Extrapolation, Parameter, ParameterKind, Target};
use bevy_reflect::Reflect;
use editor_api::ui_kit::{tr, tr_with};
use editor_api::{
    Action, ActionContext, ActionError, ActionLook, EditorRegistrar, FieldLook, WorldView,
};
use engine_api::ecs::{Component, Entity};
use std::collections::BTreeMap;

/// Adds all of them.
///
/// # Arguments
///
/// * `registrar` - The one of the plugin.
pub fn register(registrar: &mut EditorRegistrar) {
    registrar.action(ActionLook::<ChangeCurves>::new("Change curves"));
    registrar.action(ActionLook::<DeleteCurves>::new("Delete curves"));
    let kind = FieldLook::new("kind", "Modifier").choices(|world, _| {
        let known = known_modifiers(world).into_iter();
        known
            .map(|(id, label, _)| (id.to_owned(), tr(label).to_owned()))
            .collect()
    });
    registrar.action(ActionLook::<AddCurveModifier>::new("Add a modifier").field(kind));
    registrar.action(ActionLook::<ChangeCurveModifier>::new("Change a modifier"));
    registrar.action(ActionLook::<RemoveCurveModifier>::new("Remove a modifier"));
    let rate = FieldLook::new("frames_per_second", "Rate").limits(1.0, 1000.0);
    let length = ActionLook::<SetLength>::new("Change the length of the animation");
    registrar.action(length.field(rate));
}

/// A curve of the animation of an object.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct CurveOf {
    /// What is animated.
    pub object: Entity,
    /// The number that the curve moves.
    pub curve: Target,
}

impl CurveOf {
    /// The same curves, for an action.
    ///
    /// # Arguments
    ///
    /// * `curves` - Those that a panel knows.
    pub fn list(curves: &CurveSet) -> Vec<Self> {
        let curves = curves.iter().map(|(object, curve)| Self {
            object,
            curve: curve.clone(),
        });
        curves.collect()
    }
}

/// Changes whole curves together. What is not given stays as it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.change_curves")]
pub struct ChangeCurves {
    /// Those to change, or the selected ones if there is none.
    pub curves: Vec<CurveOf>,
    /// What the curves do before their first key and after their last one.
    pub extrapolation: Option<Extrapolation>,
    /// Whether they do nothing for now.
    pub is_muted: Option<bool>,
    /// Whether they refuse changes.
    pub is_locked: Option<bool>,
}

impl Action for ChangeCurves {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        chosen(ctx, &self.curves).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let label = match (self.is_muted, self.is_locked, self.extrapolation) {
            (Some(_), None, None) => tr("Mute curves"),
            (None, Some(_), None) => tr("Lock curves"),
            _ => tr("Change curves"),
        };
        change(ctx, &self.curves, label, |curve| {
            curve.is_locked = self.is_locked.unwrap_or(curve.is_locked);
            curve.is_muted = self.is_muted.unwrap_or(curve.is_muted);
            if let Some(extrapolation) = self.extrapolation.filter(|_| !curve.is_locked) {
                curve.extrapolation = extrapolation;
                curve.update();
            }
        })
    }
}

/// Removes curves, with their keys. Those that are locked stay.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.delete_curves")]
pub struct DeleteCurves {
    /// Those to remove, or the selected ones if there is none.
    pub curves: Vec<CurveOf>,
}

impl Action for DeleteCurves {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        chosen(ctx, &self.curves).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        let curves = chosen(ctx, &self.curves)?;
        let mut edit = edit_of(ctx, &curves);
        edit.delete_curves(&curves);
        edit.run(ctx, tr("Delete curves"));
        Ok(())
    }
}

/// Adds a modifier after the others of a curve: it transforms the whole curve, and leaves its keys.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.add_curve_modifier")]
pub struct AddCurveModifier {
    /// The curves that get it, or the selected ones if there is none.
    pub curves: Vec<CurveOf>,
    /// Which modifier.
    pub kind: String,
    /// Its numbers by name. Those that are missing have their usual value.
    pub settings: BTreeMap<String, f32>,
}

impl Action for AddCurveModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        unlocked(ctx, &self.curves)?;
        check_settings(ctx.world, &self.kind, &self.settings)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        change(ctx, &self.curves, tr("Change curves"), |curve| {
            curve.add_modifier(&self.kind);
            if let Some(modifier) = curve.modifiers.last_mut() {
                modifier.settings.clone_from(&self.settings);
            }
        })
    }
}

/// Changes a modifier of a curve. What is not given stays as it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.change_curve_modifier")]
pub struct ChangeCurveModifier {
    /// The curves that have it, or the selected ones if there is none.
    pub curves: Vec<CurveOf>,
    /// Its position among those of the curve, from 0.
    pub modifier: usize,
    /// Whether it does something.
    pub is_on: Option<bool>,
    /// Where it goes among those of the curve, from 0. They work one after the other.
    pub position: Option<usize>,
    /// The numbers to change, by name. The others stay as they are.
    pub settings: BTreeMap<String, f32>,
}

impl Action for ChangeCurveModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        for kind in modifier_kinds(ctx, &self.curves, self.modifier)? {
            check_settings(ctx.world, &kind, &self.settings)?;
        }
        Ok(())
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        change(ctx, &self.curves, tr("Change curves"), |curve| {
            let mut modifier = curve.modifiers.remove(self.modifier);
            modifier.is_on = self.is_on.unwrap_or(modifier.is_on);
            modifier.settings.extend(self.settings.clone());
            let position = self.position.unwrap_or(self.modifier);
            let position = position.min(curve.modifiers.len());
            curve.modifiers.insert(position, modifier);
        })
    }
}

/// Takes a modifier away from a curve.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.remove_curve_modifier")]
pub struct RemoveCurveModifier {
    /// The curves that have it, or the selected ones if there is none.
    pub curves: Vec<CurveOf>,
    /// Its position among those of the curve, from 0.
    pub modifier: usize,
}

impl Action for RemoveCurveModifier {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        modifier_kinds(ctx, &self.curves, self.modifier).map(drop)
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        change(ctx, &self.curves, tr("Change curves"), |curve| {
            curve.modifiers.remove(self.modifier);
        })
    }
}

/// Changes which frames the animation of the scene lasts. What is not given stays as it is.
#[derive(Component, Reflect, Clone, Debug, Default)]
#[component(id = "animation.set_length")]
pub struct SetLength {
    /// The first frame.
    pub start: Option<i32>,
    /// The last frame that is shown.
    pub end: Option<i32>,
    /// How many of them go by in a second.
    pub frames_per_second: Option<f32>,
}

impl Action for SetLength {
    fn check(&self, ctx: &ActionContext) -> Result<(), ActionError> {
        let old = timeline::of(ctx.world).1;
        match self.start.unwrap_or(old.start) <= self.end.unwrap_or(old.end) {
            true => Ok(()),
            false => Err(ActionError::new(tr("The end comes before the start"))),
        }
    }

    fn run(self, ctx: &mut ActionContext) -> Result<(), ActionError> {
        self.check(ctx)?;
        let mut new = timeline::of(ctx.world).1;
        new.start = self.start.unwrap_or(new.start);
        new.end = self.end.unwrap_or(new.end);
        new.frames_per_second = self.frames_per_second.unwrap_or(new.frames_per_second);
        let label = tr("Change the length of the animation");
        ctx.commands.run(label, timeline::change(ctx.world, &new));
        Ok(())
    }
}

/// The curves to work on, that are all there.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `given` - Those of the settings, or none for the selected ones.
fn chosen(ctx: &ActionContext, given: &[CurveOf]) -> Result<CurveSet, ActionError> {
    let mut curves = CurveSet::default();
    match given.is_empty() {
        true => {
            let session = ctx.session.get::<Session>();
            curves = session.map_or(curves, |session| session.curves.clone());
        }
        false => given
            .iter()
            .for_each(|it| curves.set(it.object, &it.curve, true)),
    }
    if curves.is_empty() {
        return Err(ActionError::new(tr("No curve is selected")));
    }
    let edit = Edit::of_curves(ctx.world, &curves, &Default::default());
    let is_there = |(object, target): (Entity, &Target)| {
        let curves = edit.curves.get(&object);
        curves.is_some_and(|curves| curves.get(target).is_some())
    };
    let are_there = curves.iter().all(is_there);
    match are_there {
        true => Ok(curves),
        false => Err(ActionError::new(tr("This curve does not exist"))),
    }
}

/// Refuses to work on curves that are locked. Returns all of them.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `given` - Those of the settings.
fn unlocked(ctx: &ActionContext, given: &[CurveOf]) -> Result<Vec<Curve>, ActionError> {
    let chosen = chosen(ctx, given)?;
    let edit = Edit::of_curves(ctx.world, &chosen, &Default::default());
    let curves = chosen.iter();
    let curves = curves.filter_map(|(object, target)| edit.curves.get(&object)?.get(target));
    let curves: Vec<_> = curves.cloned().collect();
    match curves.iter().any(|curve| curve.is_locked) {
        true => Err(ActionError::new(tr("These curves are locked"))),
        false => Ok(curves),
    }
}

/// What the modifier at a position is on each curve.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `given` - The curves of the settings.
/// * `modifier` - Its position, from 0.
fn modifier_kinds(
    ctx: &ActionContext,
    given: &[CurveOf],
    modifier: usize,
) -> Result<Vec<String>, ActionError> {
    let curves = unlocked(ctx, given)?;
    let kinds = curves.iter().map(|curve| curve.modifiers.get(modifier));
    let kinds: Option<Vec<_>> = kinds.map(|it| it.map(|it| it.kind.clone())).collect();
    kinds.ok_or_else(|| ActionError::new(tr("The curve has fewer modifiers")))
}

/// Refuses settings that a modifier does not have, or out of their limits. The text lists those
/// that it has. A modifier whose plugin is turned off can still be moved or stopped.
///
/// # Arguments
///
/// * `world` - Knows the modifiers.
/// * `kind` - Which modifier.
/// * `settings` - Its numbers by name.
fn check_settings(
    world: WorldView,
    kind: &str,
    settings: &BTreeMap<String, f32>,
) -> Result<(), ActionError> {
    let known = known_modifiers(world);
    let Some((.., parameters)) = known.iter().find(|(id, ..)| *id == kind) else {
        let text = tr_with("There is no modifier `{kind}`", &[("kind", &kind)]);
        return match settings.is_empty() && !kind.is_empty() {
            true => Ok(()),
            false => Err(ActionError::new(text)),
        };
    };
    let is_right = |(name, value): (&String, &f32)| {
        let parameter = parameters.iter().find(|it| it.name == name);
        parameter.is_some_and(|it| is_in_limits(it.kind, *value))
    };
    if settings.iter().all(is_right) {
        return Ok(());
    }
    let all: Vec<_> = parameters.iter().map(describe).collect();
    let text = tr_with(
        "The settings of `{kind}` are: {all}",
        &[("kind", &kind), ("all", &all.join(", "))],
    );
    Err(ActionError::new(text))
}

/// Whether a setting can have a value.
///
/// # Arguments
///
/// * `kind` - What the setting is.
/// * `value` - The value.
fn is_in_limits(kind: ParameterKind, value: f32) -> bool {
    let is_whole = value.fract() == 0.0;
    match kind {
        ParameterKind::Number { lowest, highest } => (lowest..=highest).contains(&value),
        ParameterKind::Value => value.is_finite(),
        ParameterKind::Count { lowest, highest } => is_whole && (lowest..=highest).contains(&value),
        ParameterKind::Toggle => value == 0.0 || value == 1.0,
        ParameterKind::Choice(all) => is_whole && value >= 0.0 && (value as usize) < all.len(),
    }
}

/// The name of a setting with what it can be.
///
/// # Arguments
///
/// * `parameter` - The setting.
fn describe(parameter: &Parameter) -> String {
    let name = parameter.name;
    match parameter.kind {
        ParameterKind::Number { lowest, highest } | ParameterKind::Count { lowest, highest } => {
            format!("{name} ({lowest}..{highest})")
        }
        ParameterKind::Value => name.to_owned(),
        ParameterKind::Toggle => format!("{name} (0, 1)"),
        ParameterKind::Choice(all) => {
            let all = all.iter().enumerate();
            let all = all.map(|(index, label)| format!("{index}: {}", tr(label)));
            format!("{name} ({})", all.collect::<Vec<_>>().join(", "))
        }
    }
}

/// The animation of the objects of some curves. The keys stay selected.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `curves` - The curves.
fn edit_of(ctx: &mut ActionContext, curves: &CurveSet) -> Edit {
    let keys = &ctx.session.get_or_default::<Session>().keys;
    Edit::of_curves(ctx.world, curves, keys)
}

/// Changes the curves of an action.
///
/// # Arguments
///
/// * `ctx` - What runs the action.
/// * `given` - Those of the settings.
/// * `label` - What the user reads.
/// * `change` - Changes one of them.
fn change(
    ctx: &mut ActionContext,
    given: &[CurveOf],
    label: &str,
    change: impl FnMut(&mut Curve),
) -> Result<(), ActionError> {
    let curves = chosen(ctx, given)?;
    let mut edit = edit_of(ctx, &curves);
    edit.change_curves(&curves, change);
    edit.run(ctx, label);
    Ok(())
}
