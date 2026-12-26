use crate::brush_panel::{level, number_field, switch};
use crate::target::Space;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Number, Property, choice, tr};
use mesh_detail_types::{Detail, SHORTEST};

/// What the user reads for each of them.
const MEASURES: [(Measure, &str); 3] = [
    (Measure::Screen, "On the screen"),
    (Measure::Scene, "Fixed size"),
    (Measure::Brush, "Share of the brush"),
];

/// What the user reads for each of them.
const WAYS: [(Way, &str); 3] = [
    (Way::Both, "Cut and merge"),
    (Way::Cut, "Cut"),
    (Way::Merge, "Merge"),
];

/// How the brushes change the size of the faces below them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailSettings {
    /// Whether all the brushes that can do so change them. The ones that do nothing else always do.
    pub is_on: bool,
    measure: Measure,
    /// The shortest edge, on the screen.
    points: f32,
    /// The longest edge, in the scene.
    meters: f32,
    /// The longest edge, as a part of the radius of the brush.
    share: f32,
    way: Way,
}

/// What the size of the faces is measured with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    /// The closer the user looks, the smaller they are.
    Screen,
    /// The same everywhere.
    Scene,
    /// The smaller the brush is, the smaller they are.
    Brush,
}

/// What happens to the edges that do not have the right size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Both,
    Cut,
    Merge,
}

/// The size that a stroke gives to the faces below it.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
pub struct StrokeDetail {
    /// The longest edge that is not cut at each point of the stroke, in meters, in order. The last ones take the last
    /// number.
    pub longest: Vec<f32>,
    /// Cuts the edges that are longer.
    pub cuts: bool,
    /// Merges the ends of the edges that are much shorter.
    pub merges: bool,
}

impl Default for DetailSettings {
    fn default() -> Self {
        Self {
            is_on: false,
            measure: Measure::Screen,
            points: 12.0,
            meters: 0.05,
            share: 0.25,
            way: Way::Both,
        }
    }
}

impl DetailSettings {
    /// The longest edge that is not cut, in meters.
    ///
    /// # Arguments
    ///
    /// * `radius` - The one of the brush, in meters.
    /// * `point` - The length of one point of the screen there, in meters.
    pub fn longest(&self, radius: f32, point: f32) -> f32 {
        match self.measure {
            Measure::Screen => self.points * point / SHORTEST,
            Measure::Scene => self.meters,
            Measure::Brush => self.share * radius,
        }
    }

    /// What a stroke that goes nowhere yet does.
    pub fn of_stroke(&self) -> StrokeDetail {
        StrokeDetail {
            longest: Vec::new(),
            cuts: self.way != Way::Merge,
            merges: self.way != Way::Cut,
        }
    }

    /// Lets the user choose whether the usual brushes change the faces, and how.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.is_on ^= switch(ui, tr("While sculpting"), self.is_on);
        self.size_fields(ui);
    }

    /// Lets the user choose the size of the faces.
    ///
    /// # Arguments
    ///
    /// * `ui` - What draws it.
    pub fn size_fields(&mut self, ui: &mut Ui) {
        choice_field(ui, tr("Measure"), &mut self.measure, &MEASURES);
        let on_screen = Number {
            range: 0.5..=40.0,
            decimals: 1,
            speed: 0.1,
            unit: "px",
            ..Number::default()
        };
        let in_scene = Number {
            range: 0.0001..=1000.0,
            decimals: 4,
            speed: 0.001,
            unit: "m",
            ..Number::default()
        };
        let share = Number {
            range: 0.01..=1.0,
            ..level()
        };
        match self.measure {
            Measure::Screen => number_field(ui, tr("Detail"), &mut self.points, &on_screen),
            Measure::Scene => number_field(ui, tr("Detail"), &mut self.meters, &in_scene),
            Measure::Brush => number_field(ui, tr("Detail"), &mut self.share, &share),
        }
        choice_field(ui, tr("Act"), &mut self.way, &WAYS);
    }
}

impl StrokeDetail {
    /// How large the triangles have to be at one of the points, in the space of the mesh.
    ///
    /// # Arguments
    ///
    /// * `index` - Which one.
    /// * `space` - Where the mesh is.
    pub fn at(&self, index: usize, space: &Space) -> Detail {
        let longest = self.longest.get(index).or(self.longest.last());
        Detail {
            longest: longest.map_or(f32::INFINITY, |longest| space.length(*longest)),
            cuts: self.cuts,
            merges: self.merges && longest.is_some(),
        }
    }

    /// Whether it says how large the faces have to be, and what to do for that.
    pub fn is_valid(&self) -> bool {
        let is_size = |longest: &f32| longest.is_finite() && *longest > 0.0;
        let has_sizes = !self.longest.is_empty() && self.longest.iter().all(is_size);
        has_sizes && (self.cuts || self.merges)
    }
}

impl Default for StrokeDetail {
    fn default() -> Self {
        Self {
            longest: Vec::new(),
            cuts: true,
            merges: true,
        }
    }
}

/// A list that the user picks one thing from.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `label` - Its name.
/// * `value` - What is chosen.
/// * `all` - What there is, with the names.
fn choice_field<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    all: &[(T, &'static str)],
) {
    let names: Vec<_> = all.iter().map(|(_, name)| tr(name)).collect();
    let current = all.iter().position(|(it, _)| it == value);
    let current = current.map(|index| names[index]);
    let field = |ui: &mut Ui| choice(ui, label, current, &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        *value = all[chosen].0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_depends_on_what_measures_it() {
        let settings = |measure| DetailSettings {
            measure,
            ..DetailSettings::default()
        };
        let sizes = |measure| {
            let settings = settings(measure);
            [settings.longest(1.0, 0.5), settings.longest(2.0, 1.0)]
        };
        assert_eq!(sizes(Measure::Screen), [15.0, 30.0]);
        assert_eq!(sizes(Measure::Scene), [0.05; 2]);
        assert_eq!(sizes(Measure::Brush), [0.25, 0.5]);
    }

    #[test]
    fn a_stroke_needs_a_size_and_something_to_do() {
        let new = |longest: &[f32], cuts, merges| StrokeDetail {
            longest: longest.to_vec(),
            cuts,
            merges,
        };
        assert!(new(&[0.1], true, false).is_valid());
        assert!(new(&[0.1, 0.2], false, true).is_valid());
        for wrong in [&[][..], &[0.0], &[0.1, f32::NAN], &[f32::INFINITY]] {
            assert!(!new(wrong, true, true).is_valid());
        }
        assert!(!new(&[0.1], false, false).is_valid());
    }
}
