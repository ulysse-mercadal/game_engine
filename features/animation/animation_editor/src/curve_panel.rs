//! The numbers of the selected key, and what transforms its curve.

use crate::edit::{Edit, KeyChange};
use crate::menus::{EASINGS, EXTRAPOLATIONS, HANDLES, interpolations};
use crate::session::{CurveSet, Session};
use crate::shown::{self, Channel, Shown};
use animation_types::{
    Curve, CurveModifiers, Evaluator, HandleKind, Key, Parameter, ParameterKind, Target,
};
use editor_api::egui::{Id, ScrollArea, Ui};
use editor_api::ui_kit::{
    Button, Entry, Icon, Number, Property, check_row, choice, empty_state, header, menu, number,
    section, tr,
};
use editor_api::{Panel, PanelContext, WorldView};
use engine_api::Extensions;
use engine_api::ecs::Entity;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct CurvePanel;

/// A curve that the user edits, and its selected keys.
struct Edited<'b, 'a> {
    channel: &'b Channel<'a>,
    chosen: Vec<usize>,
}

impl Panel for CurvePanel {
    fn title(&self) -> &str {
        "Curve"
    }

    fn icon(&self) -> Icon {
        Icon::Curve
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        shown::show(ui, ctx, draw);
    }
}

fn draw(ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session, shown: &Shown) {
    let Some(edited) = edited(session, shown) else {
        let help = tr("Click a curve in the list, or one of its keys.");
        return empty_state(ui, Icon::Curve, tr("No curve is selected"), help);
    };
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(&edited.channel.name);
        });
        let is_ready = !edited.channel.curve.is_locked && !session.is_moving();
        ui.add_enabled_ui(is_ready, |ui| {
            if !edited.chosen.is_empty() {
                let id = Id::unique("animation.key");
                section(ui, id, tr("Key"), 0.0, |ui| {
                    key(ui, ctx, session, &edited);
                });
            }
            let id = Id::unique("animation.curve");
            section(ui, id, tr("Curve"), 0.0, |ui| {
                extrapolation(ui, ctx, session, &edited);
            });
            modifiers(ui, ctx, session, &edited);
        });
    });
}

/// The selected curve, or the one of the selected keys if they all have the same.
fn edited<'b, 'a>(session: &Session, shown: &'b Shown<'a>) -> Option<Edited<'b, 'a>> {
    let mut with_keys = session
        .keys
        .iter()
        .map(|(entity, target, _)| (entity, target));
    let only = with_keys.next().filter(|_| with_keys.next().is_none());
    let (entity, target) = session.curves.single().or(only)?;
    let mut channels = shown.channels.iter();
    let channel = channels.find(|it| it.entity == entity && it.curve.target == *target)?;
    let chosen = session.keys.of(entity, target);
    Some(Edited {
        channel,
        chosen: chosen.into_iter().flatten().copied().collect(),
    })
}

impl Edited<'_, '_> {
    fn keys(&self) -> impl Iterator<Item = &Key> {
        let keys = &self.channel.curve.keys;
        self.chosen.iter().filter_map(|index| keys.get(*index))
    }

    /// What the keys have in common.
    fn common<T: PartialEq>(&self, of: impl Fn(&Key) -> T) -> Option<T> {
        let mut values = self.keys().map(of);
        let first = values.next()?;
        values.all(|value| value == first).then_some(first)
    }

    fn change(
        &self,
        ctx: &mut PanelContext,
        session: &mut Session,
        gesture: Option<Id>,
        change: impl FnOnce(&mut Curve) -> Option<BTreeSet<usize>>,
    ) {
        let (entity, target): (Entity, &Target) = (self.channel.entity, &self.channel.curve.target);
        let mut set = CurveSet::default();
        set.set(entity, target, true);
        let mut edit = Edit::of_curves(ctx.world, &set, &session.keys);
        let original = edit.clone();
        let curves = edit.curves.get_mut(&entity);
        let Some(curve) = curves.and_then(|curves| curves.get_mut(target)) else {
            return;
        };
        if let Some(chosen) = change(curve) {
            edit.keys.set(entity, target, chosen);
        }
        edit.run_from(&original, ctx.commands, tr("Change curves"), gesture);
        session.select(edit.keys);
    }
}

fn key(ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session, edited: &Edited) {
    let keys = &edited.channel.curve.keys;
    let chosen: BTreeSet<_> = edited.chosen.iter().copied().collect();
    if let [index] = edited.chosen[..]
        && let Some(key) = keys.get(index)
    {
        let options = Number {
            decimals: 1,
            speed: 0.1,
            step: Some(1.0),
            ..Number::default()
        };
        let name = tr("Frame");
        let (new, _) =
            Property::new(name).show(ui, |ui| number(ui, name, f64::from(key.frame), &options));
        if let Some(new) = new {
            let mut frame = new.value as f32;
            if new.gesture.is_some() {
                // A drag would remove the keys that it goes over.
                let before = index.checked_sub(1).and_then(|it| keys.get(it));
                let after = keys.get(index + 1);
                let lowest = before.map_or(f32::MIN, |key| key.frame + 1.0);
                let highest = after.map_or(f32::MAX, |key| key.frame - 1.0);
                frame = frame.min(highest).max(lowest.min(key.frame));
            }
            edited.change(ctx, session, new.gesture, |curve| {
                Some(curve.change(&chosen, |_, key| key.frame = frame))
            });
        }
    }
    let factor = edited.channel.factor;
    let name = tr("Value");
    let value = edited.common(|key| f64::from(key.value * factor));
    let (new, _) = Property::new(name).show(ui, |ui| number(ui, name, value, &of_value(factor)));
    if let Some(new) = new {
        let value = new.value as f32 / factor;
        edited.change(ctx, session, new.gesture, |curve| {
            Some(curve.change(&chosen, |_, key| key.value = value))
        });
    }
    if let Some(change) = shape(ui, ctx.world, edited) {
        edited.change(ctx, session, None, |curve| {
            Some(curve.change(&chosen, |_, key| change.apply(key)))
        });
    }
}

/// How to show a value of the curve, once multiplied by the factor of its channel.
fn of_value(factor: f32) -> Number {
    let is_angle = factor != 1.0;
    Number {
        decimals: 3,
        unit: if is_angle { "°" } else { "" },
        speed: if is_angle { 0.5 } else { 0.01 },
        ..Number::default()
    }
}

/// How the curve goes from the selected keys to the next ones.
fn shape(ui: &mut Ui, world: WorldView, edited: &Edited) -> Option<KeyChange> {
    let all = interpolations(world);
    let labels: Vec<_> = all.iter().map(|(_, label, _)| tr(label)).collect();
    let current = edited.common(|key| key.interpolation.clone());
    let current = current.map(|current| {
        let known = all.iter().position(|(id, ..)| *id == current);
        known.map_or(current, |index| labels[index].to_owned())
    });
    let name = tr("Interpolation");
    let show = |ui: &mut Ui| choice(ui, name, current.as_deref(), &labels);
    let (chosen, _) = Property::new(name).show(ui, show);
    let mut change = chosen.map(|index| KeyChange::Interpolation(all[index].0.to_owned()));
    let uses = Uses::of(world, edited);
    if uses.easing {
        let easing = edited.common(|key| key.easing);
        let easing = pick(ui, tr("Easing"), easing, &EASINGS);
        change = change.or(easing.map(KeyChange::Easing));
    }
    for (is_right, name, is_used) in [
        (false, tr("Left handle"), uses.left),
        (true, tr("Right handle"), uses.right),
    ] {
        if !is_used {
            continue;
        }
        let kind = |key: &Key| {
            if is_right {
                key.right.kind
            } else {
                key.left.kind
            }
        };
        let chosen: Option<HandleKind> = pick(ui, name, edited.common(kind), &HANDLES);
        change = change.or(chosen.map(|kind| KeyChange::Handle(is_right, kind)));
    }
    change
}

/// What changes something for at least one of the selected keys.
#[derive(Default)]
struct Uses {
    easing: bool,
    left: bool,
    right: bool,
}

impl Uses {
    fn of(world: WorldView, edited: &Edited) -> Self {
        let mut uses = Self::default();
        let Some(extensions) = world.resource::<Extensions>() else {
            return uses;
        };
        let evaluator = Evaluator::new(&extensions);
        let keys = &edited.channel.curve.keys;
        for index in &edited.chosen {
            let Some(key) = keys.get(*index) else {
                continue;
            };
            let before = index.checked_sub(1).map_or(key, |before| &keys[before]);
            uses.easing |= evaluator.has_easing(key);
            uses.left |= evaluator.has_handles(before);
            uses.right |= evaluator.has_handles(key);
        }
        uses
    }
}

/// A list where one value is chosen. Returns another one.
fn pick<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    current: Option<T>,
    all: &[(&str, T)],
) -> Option<T> {
    let labels: Vec<_> = all.iter().map(|(label, _)| tr(label)).collect();
    let current = all.iter().position(|(_, value)| Some(*value) == current);
    let current = current.map(|index| labels[index]);
    let show = |ui: &mut Ui| choice(ui, name, current, &labels);
    let (chosen, _) = Property::new(name).show(ui, show);
    chosen.map(|index| all[index].1)
}

fn extrapolation(ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session, edited: &Edited) {
    let current = Some(edited.channel.curve.extrapolation);
    if let Some(chosen) = pick(ui, tr("Extrapolation"), current, &EXTRAPOLATIONS) {
        edited.change(ctx, session, None, |curve| {
            curve.extrapolation = chosen;
            curve.update();
            None
        });
    }
}

/// What the user does with a modifier.
enum ModifierChange {
    Toggle,
    Remove,
    Up,
    Down,
    Set(&'static str, f32, Option<Id>),
}

fn modifiers(ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session, edited: &Edited) {
    let known = known_modifiers(ctx.world);
    let applied = &edited.channel.curve.modifiers;
    let mut change = None;
    for (index, modifier) in applied.iter().enumerate() {
        let known = known.iter().find(|(id, ..)| *id == modifier.kind);
        let label = known.map_or(modifier.kind.as_str(), |(_, label, _)| tr(label));
        ui.push_id(index, |ui| {
            let id = Id::unique(("animation.modifier", index));
            let title = header(ui, id, Icon::Curve, label, Some(modifier.is_on));
            let mut set = |new| change = Some((index, new));
            if title.is_toggled {
                set(ModifierChange::Toggle);
            }
            menu(&title.options, |ui| {
                let up = Entry::new(tr("Move up")).enabled(index > 0);
                if up.show(ui).clicked() {
                    set(ModifierChange::Up);
                }
                let down = Entry::new(tr("Move down")).enabled(index + 1 < applied.len());
                if down.show(ui).clicked() {
                    set(ModifierChange::Down);
                }
                let remove = Entry::new(tr("Remove")).icon(Icon::Delete);
                if remove.show(ui).clicked() {
                    set(ModifierChange::Remove);
                }
            });
            let parameters = known.map_or(&[][..], |(.., parameters)| parameters);
            for it in parameters.iter().filter(|_| title.is_open) {
                let value = modifier.settings.get(it.name).copied();
                let factor = edited.channel.factor;
                if let Some((value, gesture)) = parameter(ui, it, value, factor) {
                    set(ModifierChange::Set(it.name, value, gesture));
                }
            }
        });
    }
    if let Some((index, change)) = change {
        apply(ctx, session, edited, index, change);
    }
    let button = Button::new(tr("Add a modifier")).icon(Icon::Add);
    let button = button.wide().show(ui);
    menu(&button, |ui| {
        for (id, label, _) in &known {
            if Entry::new(tr(label)).show(ui).clicked() {
                edited.change(ctx, session, None, |curve| {
                    curve.add_modifier(id);
                    None
                });
            }
        }
    });
}

fn apply(
    ctx: &mut PanelContext,
    session: &mut Session,
    edited: &Edited,
    index: usize,
    change: ModifierChange,
) {
    let gesture = match change {
        ModifierChange::Set(_, _, gesture) => gesture,
        _ => None,
    };
    edited.change(ctx, session, gesture, |curve| {
        let modifiers = &mut curve.modifiers;
        match change {
            ModifierChange::Toggle => modifiers[index].is_on = !modifiers[index].is_on,
            ModifierChange::Remove => _ = modifiers.remove(index),
            ModifierChange::Up => modifiers.swap(index - 1, index),
            ModifierChange::Down => modifiers.swap(index, index + 1),
            ModifierChange::Set(name, value, _) => {
                modifiers[index].settings.insert(name.to_owned(), value);
            }
        }
        None
    });
}

type KnownModifier = (&'static str, &'static str, &'static [Parameter]);

/// Id, label and parameters of every modifier that plugins brought.
fn known_modifiers(world: WorldView) -> Vec<KnownModifier> {
    let Some(extensions) = world.resource::<Extensions>() else {
        return Vec::new();
    };
    let all = extensions.get::<CurveModifiers>();
    all.filter_map(|it| it.call(|it| (it.id(), it.label(), it.parameters())))
        .collect()
}

/// `value` is `None` while it is the usual one. Returns a new one.
fn parameter(
    ui: &mut Ui,
    parameter: &Parameter,
    value: Option<f32>,
    factor: f32,
) -> Option<(f32, Option<Id>)> {
    let name = tr(parameter.label);
    let current = value.unwrap_or(parameter.default);
    let line = Property::new(name).changed(current != parameter.default);
    let (new, is_reset) = line.show(ui, |ui| match parameter.kind {
        ParameterKind::Toggle => {
            let is_on = current != 0.0;
            check_row(ui, name, is_on).then(|| (f32::from(!is_on), None))
        }
        ParameterKind::Choice(all) => {
            let labels: Vec<_> = all.iter().map(|label| tr(label)).collect();
            let current = labels.get(current as usize).copied();
            choice(ui, name, current, &labels).map(|index| (index as f32, None))
        }
        ParameterKind::Value => {
            let edited = number(ui, name, f64::from(current * factor), &of_value(factor));
            edited.map(|it| (it.value as f32 / factor, it.gesture))
        }
        ParameterKind::Number { lowest, highest } => {
            edit_number(ui, name, current, [lowest, highest], false)
        }
        ParameterKind::Count { lowest, highest } => {
            edit_number(ui, name, current, [lowest, highest], true)
        }
    });
    match is_reset {
        true => Some((parameter.default, None)),
        false => new,
    }
}

fn edit_number(
    ui: &mut Ui,
    name: &str,
    current: f32,
    limits: [f32; 2],
    is_whole: bool,
) -> Option<(f32, Option<Id>)> {
    let [lowest, highest] = limits.map(f64::from);
    let options = Number {
        range: lowest..=highest,
        decimals: if is_whole { 0 } else { 3 },
        speed: if is_whole { 0.1 } else { 0.01 },
        step: is_whole.then_some(1.0),
        ..Number::default()
    };
    let edited = number(ui, name, f64::from(current), &options)?;
    let value = match is_whole {
        true => edited.value.round(),
        false => edited.value,
    };
    Some((value as f32, edited.gesture))
}
