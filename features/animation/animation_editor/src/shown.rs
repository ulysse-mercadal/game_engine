//! What the lists on the left of the panels show: the curves of the scene, by object.

use crate::session::Session;
use crate::timeline;
use animation_types::{Channels, Curve, Curves, Target, ValueKind, read};
use editor_api::egui::{Id, Ui};
use editor_api::ui_kit::{Icon, tr};
use editor_api::{ComponentLook, FieldKind, FieldLook, Looks, PanelContext, WorldView};
use engine_api::ecs::Entity;
use scene_types::Name;
use std::collections::BTreeMap;
use std::ops::Range;

/// The curves in the order of the list, and its lines.
pub struct Shown<'a> {
    pub channels: Vec<Channel<'a>>,
    pub rows: Vec<Row>,
}

/// A curve, and what the user reads about it.
pub struct Channel<'a> {
    pub entity: Entity,
    pub curve: &'a Curve,
    /// With the object and the property.
    pub name: String,
    pub object: String,
    /// With the axis, but without the object.
    pub property: String,
    /// The user reads the values multiplied by this: degrees for an angle.
    pub factor: f32,
    /// The property is a single number.
    pub is_alone: bool,
}

pub struct Row {
    /// Where it remembers that it is folded.
    pub id: Id,
    pub kind: RowKind,
    pub depth: usize,
    pub icon: Icon,
    pub label: String,
    /// Positions of the channels below it, or of its own.
    pub channels: Range<usize>,
    pub is_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// Everything that is in the list.
    Summary,
    Entity(Entity),
    /// Several numbers that go together, such as a position.
    Property,
    /// Its number among those of the property.
    Channel(u32),
}

const LETTERS: [&str; 4] = ["X", "Y", "Z", "W"];

/// The entities to list, with their curves: the selected ones, or all those that are
/// animated.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `session` - What the panels remember.
fn listed<'a>(
    ctx: &PanelContext<'a>,
    session: &Session,
) -> Vec<(Entity, impl std::ops::Deref<Target = Curves> + use<'a>)> {
    let entities: Vec<_> = match session.shows_all {
        true => {
            let animated = ctx.world.query::<(Entity, &Curves)>();
            animated.iter().map(|(entity, _)| entity).collect()
        }
        false => ctx.selection.entities().to_vec(),
    };
    let world = ctx.world;
    let entities = entities.into_iter();
    entities
        .filter_map(|entity| Some((entity, world.get::<Curves>(entity)?)))
        .collect()
}

/// Reads what every panel needs, and draws one of them.
///
/// The session only forgets keys at the first panel of each frame: what a panel just
/// selected may only be there at the next frame.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `ctx` - What the panel can read and change.
/// * `draw` - Draws the panel.
pub fn show(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    draw: impl FnOnce(&mut Ui, &mut PanelContext, &mut Session, &Shown),
) {
    let mut session = ctx.session.remove::<Session>().unwrap_or_default();
    let is_first = timeline::update(ui, ctx, &mut session);
    let listed = listed(ctx, &session);
    let curves = listed.iter().map(|(entity, curves)| (*entity, &**curves));
    let curves: BTreeMap<_, _> = curves.collect();
    if is_first {
        session.keep(&curves);
    }
    let shown = Shown::new(ctx.world, ctx.looks, &session, &curves);
    draw(ui, ctx, &mut session, &shown);
    ctx.session.insert(session);
}

impl<'a> Shown<'a> {
    /// Reads the lines of the list and their curves.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `looks` - How components are shown.
    /// * `session` - What the panels remember.
    /// * `listed` - The entities to list, with their curves.
    fn new(
        world: WorldView,
        looks: &Looks,
        session: &Session,
        listed: &BTreeMap<Entity, &'a Curves>,
    ) -> Self {
        let mut list = List {
            world,
            looks,
            session,
            shown: Self {
                channels: Vec::new(),
                rows: Vec::new(),
            },
        };
        if !listed.is_empty() {
            let id = Id::unique("animation.summary");
            let label = tr("All keys").to_owned();
            let kind = RowKind::Summary;
            list.group(id, kind, 0, Icon::Keyframe, label, true, |list, is_open| {
                for (entity, curves) in listed {
                    list.entity(*entity, curves, is_open);
                }
            });
        }
        list.shown
    }
}

struct List<'a, 'b> {
    world: WorldView<'b>,
    looks: &'b Looks,
    session: &'b Session,
    shown: Shown<'a>,
}

impl<'a> List<'a, '_> {
    /// Adds a line, then what is below. Folded, only the channels are added.
    ///
    /// # Arguments
    ///
    /// * `id` - What tells it from the others.
    /// * `kind` - What it is for.
    /// * `depth` - How many groups it is in.
    /// * `icon` - Its icon.
    /// * `label` - What the user reads.
    /// * `is_shown` - Whether the line is there. It is not in a folded group.
    /// * `content` - Adds what is below, from whether it is open.
    #[allow(clippy::too_many_arguments)]
    fn group(
        &mut self,
        id: Id,
        kind: RowKind,
        depth: usize,
        icon: Icon,
        label: String,
        is_shown: bool,
        content: impl FnOnce(&mut Self, bool),
    ) {
        let is_open = !self.session.folded.contains(&id);
        let first = self.shown.channels.len();
        let row = self.shown.rows.len();
        if is_shown {
            self.shown.rows.push(Row {
                id,
                kind,
                depth,
                icon,
                label,
                channels: first..first,
                is_open,
            });
        }
        content(self, is_shown && is_open);
        if is_shown {
            self.shown.rows[row].channels.end = self.shown.channels.len();
        }
    }

    /// Adds the line of an entity, with those of its properties.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `curves` - The curves.
    /// * `is_shown` - Whether the line is there. It is not in a folded group.
    fn entity(&mut self, entity: Entity, curves: &'a Curves, is_shown: bool) {
        let name = self.world.get::<Name>(entity).map(|name| name.0.clone());
        let name = name.unwrap_or_else(|| tr("Without a name").to_owned());
        let icon = self.looks.icon(self.world, entity);
        let id = Id::unique(("animation.entity", entity));
        let kind = RowKind::Entity(entity);
        let label = name.clone();
        self.group(id, kind, 1, icon, label, is_shown, |list, is_open| {
            for ((component, property), mut curves) in by_property(curves) {
                curves.sort_by_key(|curve| curve.target.channel);
                let label = property_label(list.world, list.looks, component, property);
                let mut current = None;
                list.world.inspect(entity, component, |component| {
                    current = read(component, property);
                });
                let look = list.looks.get(component);
                let part = Part {
                    entity,
                    object: name.clone(),
                    factor: factor(current.as_ref(), look, property),
                    icon: look.map_or(Icon::Plugin, |look| look.icon),
                    label,
                };
                match is_alone(current.as_ref(), &curves) {
                    true => list.channel(&part, curves[0], None, 2, is_open),
                    false => list.property(&part, &curves, is_open),
                }
            }
        });
    }

    /// Adds the line of a property, with those of its channels.
    ///
    /// # Arguments
    ///
    /// * `part` - The property that the line is for.
    /// * `curves` - The curves.
    /// * `is_shown` - Whether the line is there. It is not in a folded group.
    fn property(&mut self, part: &Part, curves: &[&'a Curve], is_shown: bool) {
        let target = &curves[0].target;
        let id = (part.entity, &target.component, &target.property);
        let id = Id::unique(("animation.property", id));
        let (kind, label) = (RowKind::Property, part.label.clone());
        self.group(id, kind, 2, part.icon, label, is_shown, |list, is_open| {
            for curve in curves {
                let letter = LETTERS.get(curve.target.channel as usize);
                list.channel(part, curve, letter.copied(), 3, is_open);
            }
        });
    }

    /// Adds a curve, with its line.
    ///
    /// # Arguments
    ///
    /// * `part` - The property that the line is for.
    /// * `curve` - The curve.
    /// * `letter` - The letter of the channel. `None` for a property that is a single number.
    /// * `depth` - How many groups it is in.
    /// * `is_shown` - Whether the line is there. It is not in a folded group.
    fn channel(
        &mut self,
        part: &Part,
        curve: &'a Curve,
        letter: Option<&str>,
        depth: usize,
        is_shown: bool,
    ) {
        let property = match letter {
            Some(letter) => format!("{} {letter}", part.label),
            None => part.label.clone(),
        };
        let index = self.shown.channels.len();
        self.shown.channels.push(Channel {
            entity: part.entity,
            curve,
            name: format!("{}, {property}", part.object),
            object: part.object.clone(),
            property,
            factor: part.factor,
            is_alone: letter.is_none(),
        });
        if is_shown {
            self.shown.rows.push(Row {
                id: Id::unique(("animation.channel", part.entity, &curve.target)),
                kind: RowKind::Channel(curve.target.channel),
                depth,
                icon: Icon::Curve,
                label: letter.unwrap_or(&part.label).to_owned(),
                channels: index..index + 1,
                is_open: false,
            });
        }
    }
}

type Property<'a> = ((&'a str, &'a str), Vec<&'a Curve>);

/// The curves of each property of each component, in the order in which they were added.
///
/// # Arguments
///
/// * `curves` - The curves.
fn by_property(curves: &Curves) -> Vec<Property<'_>> {
    let mut places = BTreeMap::new();
    let mut properties: Vec<Property> = Vec::new();
    for curve in &curves.0 {
        let Target {
            component,
            property,
            ..
        } = &curve.target;
        let name = (component.as_str(), property.as_str());
        let place = *places.entry(name).or_insert(properties.len());
        if place == properties.len() {
            properties.push((name, Vec::new()));
        }
        properties[place].1.push(curve);
    }
    properties
}

/// What the channels of a property share.
struct Part {
    entity: Entity,
    object: String,
    label: String,
    factor: f32,
    icon: Icon,
}

/// Whether the property is a single number, which has no list of its own.
///
/// Without the component, it is one if it has a single curve.
///
/// # Arguments
///
/// * `current` - The property now. `None` if it is not there anymore.
/// * `curves` - The curves.
fn is_alone(current: Option<&Channels>, curves: &[&Curve]) -> bool {
    match current {
        Some(channels) => channels.values.len() == 1,
        None => curves.len() == 1,
    }
}

/// How much larger the user reads the values of a curve: degrees for an angle.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `looks` - How components are shown.
/// * `object` - What is animated.
/// * `target` - What the curve moves.
pub fn factor_of(world: WorldView, looks: &Looks, object: Entity, target: &Target) -> f32 {
    let mut current = None;
    world.inspect(object, &target.component, |component| {
        current = read(component, &target.property);
    });
    let look = looks.get(&target.component);
    factor(current.as_ref(), look, &target.property)
}

/// How much larger the user reads the values of a property. Angles are in radians in
/// the curves, and shown in degrees.
///
/// # Arguments
///
/// * `current` - The property now. `None` if it is not there anymore.
/// * `look` - How the component is shown.
/// * `property` - The path of the property in the component.
fn factor(current: Option<&Channels>, look: Option<&ComponentLook>, property: &str) -> f32 {
    let field = look.and_then(|look| field_look(look, property));
    let is_angle = field.is_some_and(|field| field.kind == FieldKind::Angle);
    let is_rotation = current.is_some_and(|it| it.kind == ValueKind::Rotation);
    match is_rotation || is_angle {
        true => 1_f32.to_degrees(),
        false => 1.0,
    }
}

/// What the user reads for a property. The component is only named when the object could have
/// another one with the same property.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `looks` - How components are shown.
/// * `component` - The id of the component.
/// * `property` - The path of the property in the component.
pub fn property_label(world: WorldView, looks: &Looks, component: &str, property: &str) -> String {
    let look = looks.get(component);
    let label = match look.and_then(|look| field_look(look, property)) {
        Some(field) => tr(field.label).to_owned(),
        None => readable(property.rsplit('.').next().unwrap_or(property)),
    };
    if look.is_some_and(|look| look.is_always_on) {
        return label;
    }
    let known = world.component(component).map(|known| looks.title(known));
    let owner = known.unwrap_or(component);
    match label.is_empty() {
        true => owner.to_owned(),
        false => format!("{label} ({owner})"),
    }
}

/// How a property inside structures is shown, if its plugin tells it.
///
/// # Arguments
///
/// * `look` - How the component is shown.
/// * `property` - The path of the property in the component.
fn field_look<'a>(look: &'a ComponentLook, property: &str) -> Option<&'a FieldLook> {
    let mut names = property.split('.');
    let of = |fields: &'a [FieldLook], name: &str| fields.iter().find(|it| it.name == name);
    let first = of(&look.fields, names.next()?)?;
    names.try_fold(first, |field, name| of(&field.fields, name))
}

/// `field_of_view` becomes "Field of view".
///
/// # Arguments
///
/// * `name` - The name in the code.
fn readable(name: &str) -> String {
    let text = name.replace('_', " ");
    let mut letters = text.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}
