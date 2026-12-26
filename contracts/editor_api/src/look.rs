use crate::WorldView;
use engine_api::ecs::{ComponentDescriptor, Entity, Value};
use ui_kit::{Icon, tr};

/// How panels show a component. One that has none is still shown, from its type.
///
/// ```
/// # use editor_api::{ComponentLook, FieldLook};
/// # use editor_api::ui_kit::Icon;
/// ComponentLook::new("light.point", Icon::PointLight)
///     .field(FieldLook::new("range", "Range").unit("m"));
/// ```
#[derive(Clone, Debug)]
pub struct ComponentLook {
    pub id: &'static str,
    /// What the user reads. Empty for the name of its type, see [`Looks::title`].
    pub label: &'static str,
    /// Also the one of the entities that have this component, see [`Looks::icon`].
    pub icon: Icon,
    pub is_hidden: bool,
    pub is_always_on: bool,
    /// Whether objects with the component can have its icon.
    pub is_on_objects: bool,
    /// Whether it is in the menu that adds a component.
    pub is_in_menu: bool,
    pub fields: Vec<FieldLook>,
    /// Those that are rarely needed, out of the way.
    pub groups: Vec<FieldGroup>,
    /// The names of the fields that tell the most, in the code. Their values are written after the
    /// title of the component while it is closed, where the panel does that. A number without unit
    /// comes after its label, and a switch is only named when it is on.
    pub main: &'static [&'static str],
    pub outline: Option<Outline>,
}

/// Lines to draw over the scene for a selected entity, in the world.
pub type Outline = fn(WorldView, Entity) -> Vec<Vec<[f32; 3]>>;

/// Values that a text can take, with what the user reads for each one. It gets the whole component,
/// or all the settings of an action, for choices that depend on another field. Some can be missing.
pub type Choices = fn(WorldView, &Value) -> Vec<(String, String)>;

/// Fields of a component that show together. This changes nothing in how the component is saved.
#[derive(Clone, Copy, Debug)]
pub struct FieldGroup {
    /// What the user reads.
    pub label: &'static str,
    /// The names of the fields, in the code.
    pub fields: &'static [&'static str],
    pub kind: GroupKind,
}

/// How the fields of a [`FieldGroup`] are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    /// Below a title that starts closed, with a summary of their values.
    Fold,
    /// In a single field with a letter for each axis. They are the three switches of X, Y and Z:
    /// anything else shows as a [`Fold`](Self::Fold).
    Axes,
}

#[derive(Clone, Debug)]
pub struct FieldLook {
    /// In the code.
    pub name: &'static str,
    /// What the user reads.
    pub label: &'static str,
    pub unit: &'static str,
    pub decimals: Option<usize>,
    pub kind: FieldKind,
    /// The smallest and the largest value.
    pub limits: Option<[f64; 2]>,
    /// The number that an option gets when it is turned on, and a new item of a list when it is
    /// added. A switch is on unless it is 0.
    pub start: Option<f64>,
    /// What an option that is turned off shows, or an empty list. Empty for the usual text.
    pub absent: &'static str,
    /// What a structure is made of.
    pub fields: Vec<FieldLook>,
    /// For a text that is one of a list.
    pub choices: Option<Choices>,
    /// What the user reads for the variants of an enum: in the code, then in the editor.
    pub variants: &'static [(&'static str, &'static str)],
    /// Whether a structure or a list starts closed, with a summary of its values.
    pub is_closed: bool,
    /// Whether the user does not see it, because only the editor fills it.
    pub is_hidden: bool,
}

/// What the numbers of a field mean.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldKind {
    #[default]
    Plain,
    /// Red, green and blue, linear.
    Color,
    /// In radians. The user sees degrees.
    Angle,
    /// A factor for each axis. The user can change them together.
    Scale,
    /// The name of a layer of the scene.
    Layer,
    /// The path of a file, from the folder of the assets. Its kind has this id, see the
    /// panel of the assets.
    File(&'static str),
}

impl ComponentLook {
    /// A component without any field.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the component.
    /// * `icon` - The icon of the component. The objects that have it can get it too, see
    ///   [`Looks::icon`].
    pub fn new(id: &'static str, icon: Icon) -> Self {
        Self {
            id,
            label: "",
            icon,
            is_hidden: false,
            is_always_on: false,
            is_on_objects: true,
            is_in_menu: true,
            fields: Vec::new(),
            groups: Vec::new(),
            main: &[],
            outline: None,
        }
    }

    /// Gives it a name that the user understands.
    ///
    /// # Arguments
    ///
    /// * `label` - The name, in English. It is translated like the other texts of the plugin.
    pub fn named(mut self, label: &'static str) -> Self {
        self.label = label;
        self
    }

    /// For a component that plugins keep for themselves, or that has its own place in
    /// the editor.
    ///
    /// # Arguments
    ///
    /// * `id` - The one of the component.
    pub fn hidden(id: &'static str) -> Self {
        Self {
            is_hidden: true,
            ..Self::new(id, Icon::Group)
        }
    }

    /// Takes away the box that turns the component off.
    pub fn always_on(mut self) -> Self {
        self.is_always_on = true;
        self
    }

    /// Keeps the icon out of the hierarchy, for a component that does not tell what an object is.
    pub fn without_object_icon(mut self) -> Self {
        self.is_on_objects = false;
        self
    }

    /// Takes it out of the menu that adds a component: it does nothing alone, and has its own
    /// button in another panel.
    pub fn added_elsewhere(mut self) -> Self {
        self.is_in_menu = false;
        self
    }

    /// Adds a field.
    ///
    /// # Arguments
    ///
    /// * `field` - The field.
    pub fn field(mut self, field: FieldLook) -> Self {
        self.fields.push(field);
        self
    }

    /// Puts fields together, see [`FieldGroup`]. The group is where the last of them would be.
    ///
    /// # Arguments
    ///
    /// * `label` - Its title, in English.
    /// * `fields` - The names of the fields, in the code.
    pub fn group(mut self, label: &'static str, fields: &'static [&'static str]) -> Self {
        self.groups.push(FieldGroup {
            label,
            fields,
            kind: GroupKind::Fold,
        });
        self
    }

    /// Puts three switches in a single field, one for each axis.
    ///
    /// # Arguments
    ///
    /// * `label` - What the user reads before the field, in English.
    /// * `fields` - The names of the switches in the code, for X, Y and Z.
    pub fn axes(mut self, label: &'static str, fields: &'static [&'static str; 3]) -> Self {
        self.groups.push(FieldGroup {
            label,
            fields,
            kind: GroupKind::Axes,
        });
        self
    }

    /// See [`main`](Self::main).
    ///
    /// # Arguments
    ///
    /// * `fields` - The names of the fields, in the code.
    pub fn main(mut self, fields: &'static [&'static str]) -> Self {
        self.main = fields;
        self
    }

    /// Draws lines around the component when it is selected.
    ///
    /// # Arguments
    ///
    /// * `outline` - The lines.
    pub fn outline(mut self, outline: Outline) -> Self {
        self.outline = Some(outline);
        self
    }
}

impl FieldLook {
    /// A field that the user does not see, because only the editor fills it.
    ///
    /// # Arguments
    ///
    /// * `name` - Its name in the component.
    pub fn hidden(name: &'static str) -> Self {
        Self {
            is_hidden: true,
            ..Self::new(name, "")
        }
    }

    /// A field that shows its value as it is.
    ///
    /// # Arguments
    ///
    /// * `name` - Its name in the component.
    /// * `label` - Its name for the user.
    pub fn new(name: &'static str, label: &'static str) -> Self {
        Self {
            name,
            label,
            unit: "",
            decimals: None,
            kind: FieldKind::Plain,
            limits: None,
            start: None,
            absent: "",
            fields: Vec::new(),
            choices: None,
            variants: &[],
            is_closed: false,
            is_hidden: false,
        }
    }

    /// Writes a unit after the number.
    ///
    /// # Arguments
    ///
    /// * `unit` - The unit.
    pub fn unit(mut self, unit: &'static str) -> Self {
        self.unit = unit;
        self
    }

    /// Sets how precise the number looks.
    ///
    /// # Arguments
    ///
    /// * `decimals` - How many decimals to show.
    pub fn decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// For a number that has no largest value.
    ///
    /// # Arguments
    ///
    /// * `lowest` - The smallest value, as the user sees it.
    pub fn at_least(self, lowest: f64) -> Self {
        self.limits(lowest, f64::INFINITY)
    }

    /// Keeps the number between two values, as the user sees them: in degrees for an
    /// angle.
    ///
    /// # Arguments
    ///
    /// * `lowest` - The smallest value.
    /// * `highest` - The largest value.
    pub fn limits(mut self, lowest: f64, highest: f64) -> Self {
        self.limits = Some([lowest, highest]);
        self
    }

    /// See [`start`](Self::start). As the user sees it, like the limits.
    ///
    /// # Arguments
    ///
    /// * `start` - The value.
    pub fn starts_at(mut self, start: f64) -> Self {
        self.start = Some(start);
        self
    }

    /// Turns on a switch in the new items of a list, see [`start`](Self::start).
    pub fn starts_on(self) -> Self {
        self.starts_at(1.0)
    }

    /// See [`absent`](Self::absent).
    ///
    /// # Arguments
    ///
    /// * `text` - What the user reads.
    pub fn absent(mut self, text: &'static str) -> Self {
        self.absent = text;
        self
    }

    /// Adds a part of a structure.
    ///
    /// # Arguments
    ///
    /// * `field` - The part.
    pub fn field(mut self, field: FieldLook) -> Self {
        self.fields.push(field);
        self
    }

    /// See [`choices`](Self::choices).
    ///
    /// # Arguments
    ///
    /// * `choices` - What gives them.
    pub fn choices(mut self, choices: Choices) -> Self {
        self.choices = Some(choices);
        self
    }

    /// See [`variants`](Self::variants).
    ///
    /// # Arguments
    ///
    /// * `names` - The name of each variant in the code, with the one for the user.
    pub fn variants(mut self, names: &'static [(&'static str, &'static str)]) -> Self {
        self.variants = names;
        self
    }

    /// Closes a structure or a list until the user opens it.
    pub fn closed(mut self) -> Self {
        self.is_closed = true;
        self
    }

    /// What the user reads for a variant.
    ///
    /// # Arguments
    ///
    /// * `name` - Its name in the code.
    pub fn variant_label<'a>(&self, name: &'a str) -> &'a str {
        let known = self.variants.iter().find(|(known, _)| *known == name);
        known.map_or(name, |(_, label)| tr(label))
    }

    /// Sets how to edit the value.
    ///
    /// # Arguments
    ///
    /// * `kind` - How to edit it.
    pub fn kind(mut self, kind: FieldKind) -> Self {
        self.kind = kind;
        self
    }
}

/// The looks that plugins gave.
#[derive(Default)]
pub struct Looks {
    all: Vec<ComponentLook>,
}

impl Looks {
    /// How to show a component.
    ///
    /// # Arguments
    ///
    /// * `component` - Its id.
    pub fn get(&self, component: &str) -> Option<&ComponentLook> {
        self.all.iter().find(|look| look.id == component)
    }

    /// The name of a component for the user, in their language. Without a look that gives one, it is
    /// the name of its type.
    ///
    /// # Arguments
    ///
    /// * `component` - The one to name.
    pub fn title(&self, component: &ComponentDescriptor) -> &'static str {
        let label = self.get(component.id).map_or("", |look| look.label);
        match label.is_empty() {
            true => (component.type_info)().type_path_table().short_path(),
            false => tr(label),
        }
    }

    /// The one of the first component that has a look and tells what the entity is, in the order
    /// of the plugins of the project. Otherwise the one of a group.
    ///
    /// # Arguments
    ///
    /// * `world` - Where the entity is.
    /// * `entity` - The one to show.
    pub fn icon(&self, world: WorldView, entity: Entity) -> Icon {
        let components = world.components_of(entity);
        let mut visible = self.all.iter().filter(|look| !look.is_hidden);
        let found = visible.find(|look| look.is_on_objects && components.contains(&look.id));
        found.map_or(Icon::Group, |look| look.icon)
    }

    /// Adds those of a plugin, for the editor.
    ///
    /// # Arguments
    ///
    /// * `looks` - How to show the components of the plugin.
    pub fn extend(&mut self, looks: &[ComponentLook]) {
        self.all.extend_from_slice(looks);
    }
}
