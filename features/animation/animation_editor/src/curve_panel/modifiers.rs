//! What transforms the selected curve.

use super::{Edited, act, of_value};
use crate::curve_actions::{AddCurveModifier, ChangeCurveModifier, RemoveCurveModifier};
use animation_types::{AppliedModifier, CurveModifiers, Parameter, ParameterKind};
use editor_api::egui::{Id, Ui};
use editor_api::ui_kit::{
    Button, Entry, Fold, Icon, Number, Property, SEPARATOR, check_row, choice, header, menu,
    number, size, tr,
};
use editor_api::{PanelContext, WorldView};
use engine_api::Extensions;
use std::collections::BTreeMap;

/// What the user does with a modifier.
enum ModifierChange {
    Toggle,
    Remove,
    Up,
    Down,
    Set(&'static str, f32, Option<Id>),
}

pub type KnownModifier = (&'static str, &'static str, &'static [Parameter]);

/// The modifiers of the curve, with a menu to add one.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `edited` - The curve and its selected keys.
pub(super) fn modifiers(ui: &mut Ui, ctx: &mut PanelContext, edited: &Edited) {
    let known = known_modifiers(ctx.world);
    let applied = &edited.channel.curve.modifiers;
    let mut change = None;
    for (index, modifier) in applied.iter().enumerate() {
        let known = known.iter().find(|(id, ..)| *id == modifier.kind);
        let place = [index, applied.len()];
        let new = ui.push_id(index, |ui| {
            modifier_block(ui, modifier, known, place, edited.channel.factor)
        });
        if let Some(new) = new.inner {
            change = Some((index, new));
        }
    }
    if let Some((index, change)) = change {
        apply(ctx, edited, index, change);
    }
    let button = Button::new(tr("Add a modifier")).icon(Icon::Add);
    let button = button.wide().show(ui);
    menu(&button, |ui| {
        for (id, label, _) in &known {
            if Entry::new(tr(label)).show(ui).clicked() {
                ctx.commands.act(&AddCurveModifier {
                    curves: edited.curves(),
                    kind: (*id).to_owned(),
                    settings: BTreeMap::new(),
                });
            }
        }
    });
}

/// A modifier, with its menu and its settings. Returns what the user asked for.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `modifier` - The modifier.
/// * `known` - What its plugin tells about it. `None` if the plugin is not there.
/// * `place` - Its position among those of the curve, then how many there are.
/// * `factor` - How much larger the user reads the values of the curve.
fn modifier_block(
    ui: &mut Ui,
    modifier: &AppliedModifier,
    known: Option<&KnownModifier>,
    place: [usize; 2],
    factor: f32,
) -> Option<ModifierChange> {
    let [index, count] = place;
    let label = known.map_or(modifier.kind.as_str(), |(_, label, _)| tr(label));
    let id = Id::unique(("animation.modifier", index));
    let title = header(ui, id, Icon::Modifier, label, Some(modifier.is_on));
    let mut change = title.is_toggled.then_some(ModifierChange::Toggle);
    menu(&title.options, |ui| {
        let up = Entry::new(tr("Move up")).enabled(index > 0);
        if up.show(ui).clicked() {
            change = Some(ModifierChange::Up);
        }
        let down = Entry::new(tr("Move down")).enabled(index + 1 < count);
        if down.show(ui).clicked() {
            change = Some(ModifierChange::Down);
        }
        let remove = Entry::new(tr("Remove")).icon(Icon::Delete);
        if remove.show(ui).clicked() {
            change = Some(ModifierChange::Remove);
        }
    });
    if !title.is_open {
        return change;
    }
    ui.add_space(2.0);
    let parameters = known.map_or(&[][..], |(.., parameters)| parameters);
    settings(ui, id, modifier, parameters, factor).or(change)
}

/// The settings of a modifier, with the details in a group that can be closed. Returns the one
/// that the user changed.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `id` - The id of the modifier.
/// * `modifier` - The modifier.
/// * `parameters` - What its plugin tells about each setting.
/// * `factor` - How much larger the user reads the values of the curve.
fn settings(
    ui: &mut Ui,
    id: Id,
    modifier: &AppliedModifier,
    parameters: &[Parameter],
    factor: f32,
) -> Option<ModifierChange> {
    let mut change = None;
    let value = |it: &Parameter| modifier.settings.get(it.name).copied();
    let mut line = |ui: &mut Ui, it: &Parameter, indent| {
        if let Some((value, gesture)) = parameter(ui, it, indent, value(it), factor) {
            change = Some(ModifierChange::Set(it.name, value, gesture));
        }
    };
    let (details, main): (Vec<_>, Vec<_>) = parameters.iter().partition(|it| it.is_detail);
    main.into_iter().for_each(|it| line(ui, it, 0.0));
    if !details.is_empty() {
        let texts = details
            .iter()
            .filter_map(|it| detail_text(it, value(it), factor));
        let summary = texts.collect::<Vec<_>>().join(SEPARATOR);
        let group = Fold::new(id.with("details"), tr("Details")).closed(&summary);
        group.show(ui, |ui| {
            let details = details.into_iter();
            details.for_each(|it| line(ui, it, size::INDENT));
        });
    }
    change
}

/// Does what the user asked for with a modifier.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `edited` - The curve and its selected keys.
/// * `modifier` - Its position among those of the curve.
/// * `change` - What they asked for.
fn apply(ctx: &mut PanelContext, edited: &Edited, modifier: usize, change: ModifierChange) {
    let curves = edited.curves();
    if matches!(change, ModifierChange::Remove) {
        return ctx.commands.act(&RemoveCurveModifier { curves, modifier });
    }
    let mut new = ChangeCurveModifier {
        curves,
        modifier,
        ..ChangeCurveModifier::default()
    };
    let mut gesture = None;
    match change {
        ModifierChange::Toggle => {
            new.is_on = Some(!edited.channel.curve.modifiers[modifier].is_on);
        }
        ModifierChange::Up => new.position = Some(modifier - 1),
        ModifierChange::Down => new.position = Some(modifier + 1),
        ModifierChange::Set(name, value, drag) => {
            new.settings.insert(name.to_owned(), value);
            gesture = drag;
        }
        ModifierChange::Remove => {}
    }
    act(ctx, gesture, &new);
}

/// The id, the label and the parameters of every modifier that plugins brought.
///
/// # Arguments
///
/// * `world` - The scene.
pub fn known_modifiers(world: WorldView) -> Vec<KnownModifier> {
    let Some(extensions) = world.resource::<Extensions>() else {
        return Vec::new();
    };
    let all = extensions.get::<CurveModifiers>();
    all.filter_map(|it| it.call(|it| (it.id(), it.label(), it.parameters())))
        .collect()
}

/// What a closed group says about a setting. `None` for one that is as usual, unless it is
/// a choice.
///
/// # Arguments
///
/// * `parameter` - The setting.
/// * `value` - What the user chose. `None` while it is the usual one.
/// * `factor` - How much larger the user reads the values of the curve.
fn detail_text(parameter: &Parameter, value: Option<f32>, factor: f32) -> Option<String> {
    let current = value.unwrap_or(parameter.default);
    let name = tr(parameter.label);
    if let ParameterKind::Choice(all) = parameter.kind {
        return all.get(current as usize).map(|label| tr(label).to_owned());
    }
    if current == parameter.default {
        return None;
    }
    let shown = match parameter.kind {
        ParameterKind::Toggle => return Some(name.to_owned()),
        ParameterKind::Value => current * factor,
        _ => current,
    };
    let rounded = (f64::from(shown) * 1000.0).round() / 1000.0;
    Some(format!("{name} {rounded}"))
}

/// The line of a setting. Returns a new value, and the drag that it is a part of.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `parameter` - The setting.
/// * `indent` - Distance from the labels that are not in a group.
/// * `value` - What the user chose. `None` while it is the usual one.
/// * `factor` - How much larger the user reads the values of the curve.
fn parameter(
    ui: &mut Ui,
    parameter: &Parameter,
    indent: f32,
    value: Option<f32>,
    factor: f32,
) -> Option<(f32, Option<Id>)> {
    let name = tr(parameter.label);
    let current = value.unwrap_or(parameter.default);
    let line = Property::new(name)
        .changed(current != parameter.default)
        .indent(indent);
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

/// The field of a parameter. Returns the new number, and the gesture that changes it.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `name` - The name of the parameter, for the user.
/// * `current` - The number.
/// * `limits` - The lowest and the highest.
/// * `is_whole` - Whether it has no decimals.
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
