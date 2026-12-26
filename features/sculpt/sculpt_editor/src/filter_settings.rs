use crate::axes::AxesOf;
use crate::brush_panel::{number_field, switch};
use crate::cloth_panel;
use crate::symmetry_panel::axes;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Icon, Number, Property, choice, tr};
use engine_api::Extensions;
use sculpt_editor_types::{SculptFilterKind, sculpt_filters};
use sculpt_types::{ClothFeel, ClothFilter, FilterEffect};

/// What the filters of a tool change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filtered {
    Shape,
    /// The shape, that moves as cloth.
    Cloth,
    Color,
}

/// What the user chose for the filters of a tool.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterSettings {
    filtered: Filtered,
    /// Id of the current one. Empty for the first one.
    filter: String,
    /// How much of it comes with the same motion of the mouse.
    pub strength: f32,
    /// What the cloth is made of.
    pub cloth: ClothFeel,
    pub axes: [bool; 3],
    pub axes_of: AxesOf,
    /// Whether only the group where the user starts changes.
    pub is_group_only: bool,
}

impl Filtered {
    /// Every one, in the order of the toolbar.
    pub const ALL: [Self; 3] = [Self::Shape, Self::Cloth, Self::Color];

    /// What a filter changes.
    ///
    /// # Arguments
    ///
    /// * `kind` - The filter.
    pub fn of(kind: &SculptFilterKind) -> Self {
        match kind.effect {
            FilterEffect::Shape(_) => Self::Shape,
            FilterEffect::Cloth(_) => Self::Cloth,
            FilterEffect::Color(_) => Self::Color,
        }
    }

    /// What the user reads for the tool. English.
    pub fn label(self) -> &'static str {
        match self {
            Self::Shape => "Filter",
            Self::Cloth => "Cloth filter",
            Self::Color => "Color filter",
        }
    }

    /// The title of its settings. English.
    pub fn title(self) -> &'static str {
        match self {
            Self::Shape => "Filter of the shape",
            Self::Cloth => "Cloth filter",
            Self::Color => "Color filter",
        }
    }

    /// The icon of the tool.
    pub fn icon(self) -> Icon {
        match self {
            Self::Shape => Icon::Filter,
            Self::Cloth => Icon::Grid,
            Self::Color => Icon::Material,
        }
    }

    /// The filters of the tool.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    fn kinds(self, extensions: &Extensions) -> Vec<SculptFilterKind> {
        let mut all = sculpt_filters(extensions);
        all.retain(|kind| Self::of(kind) == self);
        all
    }
}

impl FilterSettings {
    /// What there is before the user changes something.
    ///
    /// # Arguments
    ///
    /// * `filtered` - What the filters change.
    pub fn new(filtered: Filtered) -> Self {
        Self {
            filtered,
            filter: String::new(),
            strength: 1.0,
            cloth: ClothFeel::USUAL,
            axes: [true; 3],
            axes_of: AxesOf::default(),
            is_group_only: false,
        }
    }

    /// The current filter, or `None` while no plugin has one.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn kind(&self, extensions: &Extensions) -> Option<SculptFilterKind> {
        let all = self.filtered.kinds(extensions);
        let chosen = all.iter().find(|filter| filter.id == self.filter);
        chosen.or(all.first()).copied()
    }

    /// Lets the user choose a filter, and how it works.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    /// * `extensions` - What the plugins provide.
    /// * `kind` - The current filter.
    pub fn fields(&mut self, ui: &mut Ui, extensions: &Extensions, kind: &SculptFilterKind) {
        let all = self.filtered.kinds(extensions);
        let names: Vec<_> = all.iter().map(|filter| tr(filter.label)).collect();
        let label = tr("Effect");
        let field = |ui: &mut Ui| choice(ui, label, Some(tr(kind.label)), &names);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            self.filter = all[chosen].id.to_owned();
        }
        let strength = Number {
            range: 0.0..=10.0,
            speed: 0.01,
            ..Number::default()
        };
        number_field(ui, tr("Strength"), &mut self.strength, &strength);
        if self.filtered == Filtered::Cloth {
            let is_pushed = matches!(kind.effect, FilterEffect::Cloth(ClothFilter::Push(_)));
            cloth_panel::matter_fields(ui, is_pushed, &mut self.cloth);
        }
        if self.filtered != Filtered::Color {
            axes(ui, tr("Axes"), &mut self.axes);
            self.axes_of.field(ui);
        }
        self.is_group_only ^= switch(ui, tr("Only the group"), self.is_group_only);
    }
}
