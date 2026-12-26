use crate::brush_panel::{number_field, switch};
use crate::filter::AxesOf;
use crate::symmetry_panel::axes;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Number, Property, choice, segments, tr};
use engine_api::Extensions;
use sculpt_editor_types::{SculptFilterKind, sculpt_filters};

/// What the user chose for the filters of the shape.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterSettings {
    /// Id of the current one. Empty for the first one.
    filter: String,
    /// How much of it comes with the same motion of the mouse.
    pub strength: f32,
    pub axes: [bool; 3],
    pub axes_of: AxesOf,
    /// Whether only the group where the user starts moves.
    pub is_group_only: bool,
}

impl Default for FilterSettings {
    fn default() -> Self {
        Self {
            filter: String::new(),
            strength: 1.0,
            axes: [true; 3],
            axes_of: AxesOf::default(),
            is_group_only: false,
        }
    }
}

impl FilterSettings {
    /// The current filter, or `None` while no plugin has one.
    ///
    /// # Arguments
    ///
    /// * `extensions` - What the plugins provide.
    pub fn kind(&self, extensions: &Extensions) -> Option<SculptFilterKind> {
        let all = sculpt_filters(extensions);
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
        let all = sculpt_filters(extensions);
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
        axes(ui, tr("Axes"), &mut self.axes);
        let label = tr("Axes of");
        let ways = [AxesOf::Object, AxesOf::World, AxesOf::View];
        let current = ways.iter().position(|it| *it == self.axes_of).unwrap_or(0);
        let names = [tr("The object"), tr("The world"), tr("The view")];
        let field = |ui: &mut Ui| segments(ui, label, current, &names);
        if let Some(chosen) = Property::new(label).show(ui, field).0 {
            self.axes_of = ways[chosen];
        }
        self.is_group_only ^= switch(ui, tr("Only the group"), self.is_group_only);
    }
}
