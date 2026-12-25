//! The numbers of the selected key, and what transforms its curve.

use crate::curve_actions::{
    AddCurveModifier, ChangeCurveModifier, ChangeCurves, CurveOf, RemoveCurveModifier,
};
use crate::edit::KeyChange;
use crate::key_actions::{ChangeKeys, CurveKeys};
use crate::menus::{EASINGS, EXTRAPOLATIONS, HANDLES, interpolations};
use crate::session::Session;
use crate::shown::{self, Channel, Shown};
use animation_types::{CurveModifiers, Evaluator, HandleKind, Key, Parameter, ParameterKind};
use editor_api::egui::{Align2, FontId, Id, ScrollArea, Sense, Ui, vec2};
use editor_api::ui_kit::{
    Block, Button, Entry, Fold, Icon, Number, Property, SEPARATOR, SMALL, Theme, bold, check_row,
    choice, empty_state, header, line_text, menu, number, section, size, tr, tr_with,
};
use editor_api::{Action, Panel, PanelContext, WorldView};
use engine_api::Extensions;
use std::collections::BTreeMap;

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

/// Shows the selected curve and its keys, or how to select one.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
/// * `shown` - What the panels list.
fn draw(ui: &mut Ui, ctx: &mut PanelContext, session: &mut Session, shown: &Shown) {
    let Some(edited) = edited(session, shown) else {
        let help = tr("Click a curve in the list, or one of its keys.");
        return empty_state(ui, Icon::Curve, tr("No curve is selected"), help);
    };
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        heading(ui, edited.channel);
        let is_ready = !edited.channel.curve.is_locked && !session.is_moving();
        ui.add_enabled_ui(is_ready, |ui| {
            if !edited.chosen.is_empty() {
                let title = match edited.chosen.len() {
                    1 => tr("Selected key").to_owned(),
                    count => tr_with("{count} selected keys", &[("count", &count)]),
                };
                let id = Id::unique("animation.key");
                Block::new(id, Icon::Keyframe, &title).show(ui, |ui| {
                    key(ui, ctx, &edited);
                });
                ui.add_space(6.0);
            }
            let id = Id::unique("animation.curve");
            Block::new(id, Icon::Curve, tr("Whole curve")).show(ui, |ui| {
                extrapolation(ui, ctx, &edited);
            });
            ui.add_space(6.0);
            modifiers(ui, ctx, &edited);
        });
    });
}

/// What the panel is about: the property, then the object that has it.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `channel` - The curve.
fn heading(ui: &mut Ui, channel: &Channel) {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), size::SEARCH);
    let (area, response) = ui.allocate_exact_size(space, Sense::hover());
    let center = area.left_center() + vec2(15.0, 0.0);
    let axis = channel.curve.target.channel as usize;
    let color = theme.axes.get(axis).filter(|_| !channel.is_alone);
    let color = *color.unwrap_or(&theme.secondary);
    Icon::Curve.paint(ui, center, SMALL, color);
    let line = area.with_min_x(area.left() + 30.0);
    let (font, align) = (bold(12.5), Align2::LEFT_CENTER);
    let property = line_text(ui, line, &channel.property, font, theme.text, align);
    let line = line.with_min_x(property.area.right() + 8.0);
    let object = tr_with("of {object}", &[("object", &channel.object)]);
    if line.width() > 0.0 {
        let font = FontId::proportional(12.0);
        line_text(ui, line, &object, font, theme.muted, align);
    }
    response.on_hover_text(&channel.name);
}

/// The selected curve, or the one of the selected keys if they all have the same.
///
/// # Arguments
///
/// * `session` - What the panels remember.
/// * `shown` - What the panels list.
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

    /// What the keys have in common. `None` if it is not the same for all of them.
    ///
    /// # Arguments
    ///
    /// * `of` - Reads it in a key.
    fn common<T: PartialEq>(&self, of: impl Fn(&Key) -> T) -> Option<T> {
        let mut values = self.keys().map(of);
        let first = values.next()?;
        values.all(|value| value == first).then_some(first)
    }

    /// Changes the selected keys.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the editor gives to the panel.
    /// * `gesture` - The drag that it is a part of.
    /// * `change` - What to change, for any key.
    fn change(&self, ctx: &mut PanelContext, gesture: Option<Id>, change: ChangeKeys) {
        let keys = CurveKeys {
            object: self.channel.entity,
            curve: self.channel.curve.target.clone(),
            keys: self.chosen.clone(),
        };
        let change = ChangeKeys {
            keys: vec![keys],
            ..change
        };
        act(ctx, gesture, &change);
    }

    /// The curve, for an action.
    fn curves(&self) -> Vec<CurveOf> {
        vec![CurveOf {
            object: self.channel.entity,
            curve: self.channel.curve.target.clone(),
        }]
    }
}

/// Does an action, for as long as a drag goes on if there is one.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `gesture` - The drag.
/// * `action` - What to do.
fn act<A: Action>(ctx: &mut PanelContext, gesture: Option<Id>, action: &A) {
    match gesture {
        Some(gesture) => ctx.commands.act_during(gesture, action),
        None => ctx.commands.act(action),
    }
}

/// The settings of the selected keys. The frame is only there for a single one.
///
/// While the user drags the frame, it stays between those of the keys around it: a drag
/// would remove the keys that it goes over.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `edited` - The curve and its selected keys.
fn key(ui: &mut Ui, ctx: &mut PanelContext, edited: &Edited) {
    let keys = &edited.channel.curve.keys;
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
                let before = index.checked_sub(1).and_then(|it| keys.get(it));
                let after = keys.get(index + 1);
                let lowest = before.map_or(f32::MIN, |key| key.frame + 1.0);
                let highest = after.map_or(f32::MAX, |key| key.frame - 1.0);
                frame = frame.min(highest).max(lowest.min(key.frame));
            }
            let change = ChangeKeys {
                frame: Some(frame),
                ..ChangeKeys::default()
            };
            edited.change(ctx, new.gesture, change);
        }
    }
    let factor = edited.channel.factor;
    let name = tr("Value");
    let value = edited.common(|key| f64::from(key.value * factor));
    let (new, _) = Property::new(name).show(ui, |ui| number(ui, name, value, &of_value(factor)));
    if let Some(new) = new {
        let change = ChangeKeys {
            value: Some(new.value as f32 / factor),
            ..ChangeKeys::default()
        };
        edited.change(ctx, new.gesture, change);
    }
    let id = Id::unique("animation.shape");
    let change = section(ui, id, tr("Shape"), 0.0, |ui| shape(ui, ctx.world, edited));
    if let Some(change) = change.flatten() {
        edited.change(ctx, None, ChangeKeys::default().with(change));
    }
}

/// How to show a value of the curve, once multiplied by the factor of its channel.
///
/// # Arguments
///
/// * `factor` - How much larger the user reads the values of the curve.
fn of_value(factor: f32) -> Number {
    let is_angle = factor != 1.0;
    Number {
        decimals: 3,
        unit: if is_angle { "°" } else { "" },
        speed: if is_angle { 0.5 } else { 0.01 },
        ..Number::default()
    }
}

/// How the curve goes from the selected keys to the next ones. Returns what the user
/// chose.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `world` - The scene.
/// * `edited` - The curve and its selected keys.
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
    let line = Property::new(name).indent(size::INDENT);
    let (chosen, _) = line.show(ui, show);
    let mut change = chosen.map(|index| KeyChange::Interpolation(all[index].0.to_owned()));
    let uses = Uses::of(world, edited);
    if uses.easing {
        let easing = edited.common(|key| key.easing);
        let easing = pick(ui, tr("Easing"), size::INDENT, easing, &EASINGS);
        change = change.or(easing.map(KeyChange::Easing));
    }
    change.or(handles(ui, edited, &uses))
}

/// The kinds of the handles of the selected keys. They take a single line as long as they are the
/// same on both sides.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `edited` - The curve and its selected keys.
/// * `uses` - Which handles change something.
fn handles(ui: &mut Ui, edited: &Edited, uses: &Uses) -> Option<KeyChange> {
    let left = edited.common(|key| key.left.kind);
    let right = edited.common(|key| key.right.kind);
    let curve = (edited.channel.entity, &edited.channel.curve.target);
    let id = Id::unique(("animation.handles", curve, &edited.chosen));
    let is_apart = ui.data(|data| data.get_temp(id)).unwrap_or(false);
    if uses.left && uses.right && left.is_some() && left == right && !is_apart {
        let kind = HANDLES.iter().map(|(label, _)| tr(label));
        let labels: Vec<_> = kind.chain([tr("One for each side…")]).collect();
        let current = HANDLES.iter().position(|(_, kind)| Some(*kind) == left);
        let current = current.map(|index| labels[index]);
        let name = tr("Handles");
        let show = |ui: &mut Ui| choice(ui, name, current, &labels);
        let (chosen, _) = Property::new(name).indent(size::INDENT).show(ui, show);
        let kind = chosen.map(|index| HANDLES.get(index));
        if kind == Some(None) {
            ui.data_mut(|data| data.insert_temp(id, true));
        }
        return kind.flatten().map(|(_, kind)| KeyChange::Handles(*kind));
    }
    let can_match = uses.left && uses.right;
    let sides = [
        (false, tr("Left handle"), left, uses.left),
        (true, tr("Right handle"), right, uses.right),
    ];
    let mut change = None;
    for (is_right, name, current, _) in sides.into_iter().filter(|(.., is_used)| *is_used) {
        let chosen = match current.filter(|_| can_match) {
            Some(kind) => {
                let chosen = handle_or_same(ui, name, kind);
                if chosen == Some(None) {
                    ui.data_mut(|data| data.remove::<bool>(id));
                }
                chosen.and_then(|chosen| match chosen {
                    Some(kind) => Some(KeyChange::Handle(is_right, kind)),
                    None => (left != right).then_some(KeyChange::Handles(kind)),
                })
            }
            None => pick(ui, name, size::INDENT, current, &HANDLES)
                .map(|kind| KeyChange::Handle(is_right, kind)),
        };
        change = change.or(chosen);
    }
    change
}

/// The kind of the handles of a side. Returns what the user chose, if they did. The last
/// choice, which is `Some(None)`, gives this kind to both sides.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `name` - What the user reads before it.
/// * `current` - The kind of the handles of this side.
fn handle_or_same(ui: &mut Ui, name: &str, current: HandleKind) -> Option<Option<HandleKind>> {
    let kinds = HANDLES.map(|(label, kind)| (label, Some(kind)));
    let same = ("Same on both sides", None);
    let all: Vec<_> = kinds.into_iter().chain([same]).collect();
    pick(ui, name, size::INDENT, Some(Some(current)), &all)
}

/// What changes something for at least one of the selected keys.
#[derive(Default)]
struct Uses {
    easing: bool,
    left: bool,
    right: bool,
}

impl Uses {
    /// Finds what changes something for the selected keys.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `edited` - The curve and its selected keys.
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
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `name` - What the user reads before it.
/// * `indent` - Distance from the labels that are not in a group.
/// * `current` - The value. `None` for several ones.
/// * `all` - Those that can be chosen, with their names in English.
fn pick<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    indent: f32,
    current: Option<T>,
    all: &[(&str, T)],
) -> Option<T> {
    let labels: Vec<_> = all.iter().map(|(label, _)| tr(label)).collect();
    let current = all.iter().position(|(_, value)| Some(*value) == current);
    let current = current.map(|index| labels[index]);
    let show = |ui: &mut Ui| choice(ui, name, current, &labels);
    let (chosen, _) = Property::new(name).indent(indent).show(ui, show);
    chosen.map(|index| all[index].1)
}

/// How the curve goes on before its first key and after the last one.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `edited` - The curve and its selected keys.
fn extrapolation(ui: &mut Ui, ctx: &mut PanelContext, edited: &Edited) {
    let current = Some(edited.channel.curve.extrapolation);
    if let Some(chosen) = pick(ui, tr("Extrapolation"), 0.0, current, &EXTRAPOLATIONS) {
        ctx.commands.act(&ChangeCurves {
            curves: edited.curves(),
            extrapolation: Some(chosen),
            ..ChangeCurves::default()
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

/// The modifiers of the curve, with a menu to add one.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `edited` - The curve and its selected keys.
fn modifiers(ui: &mut Ui, ctx: &mut PanelContext, edited: &Edited) {
    let known = known_modifiers(ctx.world);
    let applied = &edited.channel.curve.modifiers;
    let mut change = None;
    for (index, modifier) in applied.iter().enumerate() {
        let known = known.iter().find(|(id, ..)| *id == modifier.kind);
        let label = known.map_or(modifier.kind.as_str(), |(_, label, _)| tr(label));
        ui.push_id(index, |ui| {
            let id = Id::unique(("animation.modifier", index));
            let title = header(ui, id, Icon::Modifier, label, Some(modifier.is_on));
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
            if !title.is_open {
                return;
            }
            ui.add_space(2.0);
            let value = |it: &Parameter| modifier.settings.get(it.name).copied();
            let factor = edited.channel.factor;
            let mut line = |ui: &mut Ui, it: &Parameter, indent| {
                if let Some((value, gesture)) = parameter(ui, it, indent, value(it), factor) {
                    set(ModifierChange::Set(it.name, value, gesture));
                }
            };
            let (details, main): (Vec<_>, Vec<_>) = parameters.iter().partition(|it| it.is_detail);
            main.into_iter().for_each(|it| line(ui, it, 0.0));
            if !details.is_empty() {
                let texts = details
                    .iter()
                    .filter_map(|it| detail_text(it, value(it), factor));
                let summary = texts.collect::<Vec<_>>().join(SEPARATOR);
                let details_id = id.with("details");
                let group = Fold::new(details_id, tr("Details")).closed(&summary);
                group.show(ui, |ui| {
                    let details = details.into_iter();
                    details.for_each(|it| line(ui, it, size::INDENT));
                });
            }
        });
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

pub type KnownModifier = (&'static str, &'static str, &'static [Parameter]);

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
