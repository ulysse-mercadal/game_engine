//! The values that a material has for its whole surface.

use editor_api::egui::{Id, Ui};
use editor_api::ui_kit::{Edited, Number, Property, check_row, choice, color, number, tr};
use glam::Vec3;
use scene_types::{Material, Transparency};

/// Below this opacity there is a hole, until the user chooses.
const CUTOFF: f32 = 0.5;

/// A change to the material, and the drag that it is a part of.
pub type Change = (Material, Option<Id>);

/// Returns the new material if the user changed something.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `material` - The material.
pub fn surface_fields(ui: &mut Ui, material: &Material) -> Option<Change> {
    let mut form = Form {
        material: material.clone(),
        gesture: None,
        is_changed: false,
    };
    form.color(ui);
    let level = Number {
        range: 0.0..=1.0,
        has_gauge: true,
        ..Number::default()
    };
    let new = Material::default();
    form.number(ui, tr("Roughness"), &level, new.roughness, |it| {
        &mut it.roughness
    });
    form.number(ui, tr("Metallic"), &level, new.metallic, |it| {
        &mut it.metallic
    });
    form.number(ui, tr("Opacity"), &level, new.opacity, |it| &mut it.opacity);
    form.transparency(ui, &level);
    form.sides(ui);
    form.emission(ui);
    if material.images.normal.is_some() {
        let strength = Number {
            range: 0.0..=10.0,
            ..Number::default()
        };
        form.number(ui, tr("Relief"), &strength, new.relief, |it| &mut it.relief);
    }
    if material.images.occlusion.is_some() {
        form.number(ui, tr("Occlusion"), &level, new.occlusion, |it| {
            &mut it.occlusion
        });
    }
    form.is_changed.then_some((form.material, form.gesture))
}

struct Form {
    material: Material,
    gesture: Option<Id>,
    is_changed: bool,
}

impl Form {
    /// Changes the material if the user changed a field.
    ///
    /// # Arguments
    ///
    /// * `edited` - What the user did to the field.
    /// * `set` - Puts the new value in the material.
    fn take<T>(&mut self, edited: Edited<T>, set: impl FnOnce(&mut Material, T)) {
        set(&mut self.material, edited.value);
        self.gesture = edited.gesture;
        self.is_changed = true;
    }

    /// Changes the material at once, for a value that is not dragged.
    ///
    /// # Arguments
    ///
    /// * `value` - The new value.
    /// * `set` - Puts it in the material.
    fn reset<T>(&mut self, value: T, set: impl FnOnce(&mut Material, T)) {
        let gesture = None;
        self.take(Edited { value, gesture }, set);
    }

    /// A line with a number.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `label` - Its name, in the language of the user.
    /// * `options` - Its limits and its unit.
    /// * `new` - The value of a new material, to go back to.
    /// * `field` - Where it is in the material.
    fn number(
        &mut self,
        ui: &mut Ui,
        label: &str,
        options: &Number,
        new: f32,
        field: fn(&mut Material) -> &mut f32,
    ) {
        let value = *field(&mut self.material);
        let property = Property::new(label).changed(value != new);
        let (edited, is_reset) =
            property.show(ui, |ui| number(ui, label, f64::from(value), options));
        if let Some(edited) = edited {
            self.take(edited, |material, value| *field(material) = value as f32);
        }
        if is_reset {
            self.reset(new, |material, value| *field(material) = value);
        }
    }

    /// The line for the color.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    fn color(&mut self, ui: &mut Ui) {
        let label = tr("Color");
        let current = to_screen(self.material.color);
        let property = Property::new(label).changed(self.material.color != Vec3::ONE);
        let (edited, is_reset) = property.show(ui, |ui| color(ui, label, current));
        if let Some(edited) = edited {
            self.take(edited, |material, value| material.color = to_linear(value));
        }
        if is_reset {
            self.reset(Vec3::ONE, |material, value| material.color = value);
        }
    }

    /// The color and the strength are one value for the engine. Something that did not glow starts
    /// to when a color is chosen.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    fn emission(&mut self, ui: &mut Ui) {
        let strength = self.material.emission.max_element();
        let tint = match strength > 0.0 {
            true => self.material.emission / strength,
            false => Vec3::ONE,
        };
        let label = tr("Emission");
        let edited = Property::new(label)
            .show(ui, |ui| color(ui, label, to_screen(tint)))
            .0;
        if let Some(edited) = edited {
            let strength = if strength > 0.0 { strength } else { 1.0 };
            self.take(edited, |material, value| {
                material.emission = to_linear(value) * strength;
            });
        }
        let label = tr("Glow");
        let options = Number {
            range: 0.0..=1e6,
            ..Number::default()
        };
        let property = Property::new(label).changed(strength != 0.0);
        let field = |ui: &mut Ui| number(ui, label, f64::from(strength), &options);
        let (edited, is_reset) = property.show(ui, field);
        if let Some(edited) = edited {
            self.take(edited, |material, value| {
                material.emission = tint * value as f32;
            });
        }
        if is_reset {
            self.reset(Vec3::ZERO, |material, value| material.emission = value);
        }
    }

    /// The lines about what is behind.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `level` - The limits of a number from 0 to 1.
    fn transparency(&mut self, ui: &mut Ui, level: &Number) {
        let current = self.material.transparency;
        let names = [tr("Opaque"), tr("With holes"), tr("Blended")];
        let position = match current {
            Transparency::None => 0,
            Transparency::Holes(_) => 1,
            Transparency::Blended => 2,
        };
        let label = tr("Transparency");
        let field = |ui: &mut Ui| choice(ui, label, Some(names[position]), &names);
        let property = Property::new(label).changed(position != 0);
        let (chosen, is_reset) = property.show(ui, field);
        let chosen = chosen.or(is_reset.then_some(0));
        if let Some(chosen) = chosen {
            let value = match chosen {
                0 => Transparency::None,
                1 => Transparency::Holes(CUTOFF),
                _ => Transparency::Blended,
            };
            self.reset(value, |material, value| material.transparency = value);
        }
        if let Transparency::Holes(cutoff) = current {
            let label = tr("Threshold");
            let field = |ui: &mut Ui| number(ui, label, f64::from(cutoff), level);
            if let Some(edited) = Property::new(label).indent(12.0).show(ui, field).0 {
                self.take(edited, |material, value| {
                    material.transparency = Transparency::Holes(value as f32);
                });
            }
        }
    }

    /// The line to show both sides of the faces.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    fn sides(&mut self, ui: &mut Ui) {
        let label = tr("Double sided");
        let value = self.material.double_sided;
        let property = Property::new(label).changed(value);
        let (is_clicked, is_reset) = property.show(ui, |ui| check_row(ui, label, value));
        if is_clicked || is_reset {
            self.reset(!value, |material, value| material.double_sided = value);
        }
    }
}

/// From a linear color to the bytes of an image or of a picker.
///
/// # Arguments
///
/// * `color` - Red, green and blue, from 0 to 1.
pub fn to_screen(color: Vec3) -> [u8; 3] {
    let encode = |value: f32| match value {
        value if value <= 0.003_130_8 => value * 12.92,
        value => 1.055 * value.powf(1.0 / 2.4) - 0.055,
    };
    let color = color.clamp(Vec3::ZERO, Vec3::ONE).to_array();
    color.map(|value| (encode(value) * 255.0).round() as u8)
}

/// From the bytes of a picker to a linear color.
///
/// # Arguments
///
/// * `color` - Red, green and blue.
fn to_linear(color: [u8; 3]) -> Vec3 {
    let decode = |value: f32| match value {
        value if value <= 0.040_45 => value / 12.92,
        value => ((value + 0.055) / 1.055).powf(2.4),
    };
    Vec3::from(color.map(|value| decode(f32::from(value) / 255.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_go_to_the_screen_and_back() {
        for value in 0..=255 {
            let color = [value, 0, 255];
            assert_eq!(to_screen(to_linear(color)), color);
        }
    }
}
