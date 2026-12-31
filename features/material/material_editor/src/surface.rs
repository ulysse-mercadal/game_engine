//! The values that a material has for its whole surface.

use crate::actions::CUTOFF;
use editor_api::egui::{Id, Ui};
use editor_api::ui_kit::{
    Edited, Number, Property, SEPARATOR, beside, check_row, choice, color, color_code, number,
    size, tr,
};
use glam::Vec3;
use scene_types::{Material, Transparency};

/// A change to the material, and the drag that it is a part of.
pub type Change = (Material, Option<Id>);

/// What is drawn after a value, in the same line: the image that it goes with.
pub type Side<'a> = Option<&'a mut dyn FnMut(&mut Ui)>;

/// What the user changes in a material, one block after the other.
pub struct Form {
    material: Material,
    gesture: Option<Id>,
    is_changed: bool,
}

impl Form {
    /// Starts from the material as it is.
    ///
    /// # Arguments
    ///
    /// * `material` - The material.
    pub fn new(material: &Material) -> Self {
        Self {
            material: material.clone(),
            gesture: None,
            is_changed: false,
        }
    }

    /// The new material, if the user changed something.
    pub fn change(self) -> Option<Change> {
        self.is_changed.then_some((self.material, self.gesture))
    }

    /// The line for how rough the surface is.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `side` - Draws the image after it.
    pub fn roughness(&mut self, ui: &mut Ui, side: Side) {
        let new = Material::default().roughness;
        self.number(ui, tr("Roughness"), &level(), new, side, |it| {
            &mut it.roughness
        });
    }

    /// The line for how metallic the surface is.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `side` - Draws the image after it.
    pub fn metallic(&mut self, ui: &mut Ui, side: Side) {
        let new = Material::default().metallic;
        self.number(ui, tr("Metallic"), &level(), new, side, |it| {
            &mut it.metallic
        });
    }

    /// The line for how much the image of the relief shows.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `side` - Draws the image after it.
    pub fn relief(&mut self, ui: &mut Ui, side: Side) {
        let strength = Number {
            range: 0.0..=10.0,
            ..Number::default()
        };
        let new = Material::default().relief;
        self.number(ui, tr("Relief"), &strength, new, side, |it| &mut it.relief);
    }

    /// The line for how much the image of the occlusion shows.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `side` - Draws the image after it.
    pub fn occlusion(&mut self, ui: &mut Ui, side: Side) {
        let new = Material::default().occlusion;
        self.number(ui, tr("Occlusion"), &level(), new, side, |it| {
            &mut it.occlusion
        });
    }

    /// The lines about how it lets the light through.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    pub fn transparency(&mut self, ui: &mut Ui) {
        let new = Material::default().opacity;
        self.mode(ui);
        self.number(ui, tr("Opacity"), &level(), new, None, |it| &mut it.opacity);
        self.sides(ui);
    }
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
    /// * `side` - Draws what goes with it.
    /// * `field` - Where it is in the material.
    fn number(
        &mut self,
        ui: &mut Ui,
        label: &str,
        options: &Number,
        new: f32,
        side: Side,
        field: fn(&mut Material) -> &mut f32,
    ) {
        let value = *field(&mut self.material);
        let property = Property::new(label).changed(value != new);
        let value = f64::from(value);
        let (edited, is_reset) = property.show(ui, |ui| {
            with(ui, side, |ui| number(ui, label, value, options))
        });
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
    /// * `side` - Draws the image after it.
    pub fn color(&mut self, ui: &mut Ui, side: Side) {
        let label = tr("Color");
        let current = to_screen(self.material.color);
        let property = Property::new(label).changed(self.material.color != Vec3::ONE);
        let (edited, is_reset) =
            property.show(ui, |ui| with(ui, side, |ui| color(ui, label, current)));
        if let Some(edited) = edited {
            self.take(edited, |material, value| material.color = to_linear(value));
        }
        if is_reset {
            self.reset(Vec3::ONE, |material, value| material.color = value);
        }
    }

    /// The color and the strength are one value for the engine. Something that did not glow starts
    /// to when a color is chosen, and black does not make it forget its strength while the user
    /// still holds the mouse.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `side` - Draws the image after it.
    pub fn emission(&mut self, ui: &mut Ui, side: Side) {
        let (tint, strength) = glow(&self.material);
        let kept = kept_strength(ui, strength);
        let label = tr("Color");
        let edited = Property::new(label)
            .show(ui, |ui| {
                with(ui, side, |ui| color(ui, label, to_screen(tint)))
            })
            .0;
        if let Some(edited) = edited {
            self.take(edited, |material, value| {
                material.emission = emission_of(to_linear(value), kept);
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
    fn mode(&mut self, ui: &mut Ui) {
        let current = self.material.transparency;
        let (position, names) = mode_names(current);
        let label = tr("Mode");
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
            let field = |ui: &mut Ui| number(ui, label, f64::from(cutoff), &level());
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

/// The limits of a number from 0 to 1.
fn level() -> Number {
    Number {
        range: 0.0..=1.0,
        has_gauge: true,
        ..Number::default()
    }
}

/// A control, with something after it if there is a side.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `side` - Draws what goes after.
/// * `control` - Draws the control.
fn with<R>(ui: &mut Ui, side: Side, control: impl FnOnce(&mut Ui) -> R) -> R {
    match side {
        Some(side) => beside(ui, size::FIELD, control, side).0,
        None => control(ui),
    }
}

/// The color that a material sends, and how strong it is.
///
/// # Arguments
///
/// * `material` - The material.
fn glow(material: &Material) -> (Vec3, f32) {
    let strength = material.emission.max_element();
    match strength > 0.0 {
        true => (material.emission / strength, strength),
        false => (Vec3::ONE, 0.0),
    }
}

/// How strong a new color is: as the material, or as it was earlier in the same gesture if it is
/// black now. 1 for a material that did not glow.
///
/// # Arguments
///
/// * `ui` - Remembers it while the mouse is held. The last change comes with its release.
/// * `strength` - The one of the material, 0 if it is black.
fn kept_strength(ui: &Ui, strength: f32) -> f32 {
    let id = ui.scope_id().with("glow");
    let is_held = ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
    let last = ui.data(|data| data.get_temp::<f32>(id));
    let last = last.filter(|_| is_held).unwrap_or(1.0);
    let kept = if strength > 0.0 { strength } else { last };
    ui.data_mut(|data| match is_held {
        true => {
            data.insert_temp(id, kept);
        }
        false => {
            data.remove::<f32>(id);
        }
    });
    kept
}

/// What a material sends for a color, as strong as before however dark the color is. If it became
/// weaker, it would go away while the user chooses: the color is read again in each frame.
///
/// # Arguments
///
/// * `color` - The color. Nothing is sent for black.
/// * `strength` - How strong it is.
fn emission_of(color: Vec3, strength: f32) -> Vec3 {
    let brightest = color.max_element();
    match brightest > 0.0 {
        true => color / brightest * strength,
        false => Vec3::ZERO,
    }
}

/// What the user reads for the ways to show what is behind, and which one it is.
///
/// # Arguments
///
/// * `current` - The one of the material.
fn mode_names(current: Transparency) -> (usize, [&'static str; 3]) {
    let position = match current {
        Transparency::None => 0,
        Transparency::Holes(_) => 1,
        Transparency::Blended => 2,
    };
    (position, [tr("Opaque"), tr("With holes"), tr("Blended")])
}

/// What the block of the emission says while it is closed.
///
/// # Arguments
///
/// * `material` - The material.
pub fn emission_summary(material: &Material) -> String {
    let (tint, strength) = glow(material);
    if strength == 0.0 {
        return tr("No glow").to_owned();
    }
    let color = color_code(to_screen(tint));
    format!("{color}{SEPARATOR}{strength:.2}")
}

/// What the block of the transparency says while it is closed.
///
/// # Arguments
///
/// * `material` - The material.
pub fn transparency_summary(material: &Material) -> String {
    let (position, names) = mode_names(material.transparency);
    let mut texts = vec![names[position].to_owned()];
    if material.opacity != 1.0 {
        texts.push(format!("{:.2}", material.opacity));
    }
    if material.double_sided {
        texts.push(tr("Double sided").to_owned());
    }
    texts.join(SEPARATOR)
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
    fn a_closed_block_tells_what_is_not_usual() {
        let mut material = Material::default();
        assert_eq!(emission_summary(&material), "No glow");
        assert_eq!(transparency_summary(&material), "Opaque");
        material.emission = Vec3::new(2.0, 0.0, 0.0);
        material.opacity = 0.5;
        material.double_sided = true;
        assert_eq!(emission_summary(&material), "#FF0000 · 2.00");
        assert_eq!(
            transparency_summary(&material),
            "Opaque · 0.50 · Double sided"
        );
    }

    /// Each frame of a choice starts from the color of the frame before.
    #[test]
    fn a_dark_color_does_not_weaken_the_glow() {
        let mut material = Material {
            emission: Vec3::new(4.0, 0.0, 0.0),
            ..Material::default()
        };
        for _ in 0..10 {
            let (_, strength) = glow(&material);
            material.emission = emission_of(to_linear([90, 20, 0]), strength);
        }
        let (tint, strength) = glow(&material);
        assert!((strength - 4.0).abs() < 1e-3, "{strength}");
        assert_eq!(to_screen(tint)[0], 255);
        assert_eq!(emission_of(Vec3::ZERO, 4.0), Vec3::ZERO);
    }

    #[test]
    fn colors_go_to_the_screen_and_back() {
        for value in 0..=255 {
            let color = [value, 0, 255];
            assert_eq!(to_screen(to_linear(color)), color);
        }
    }
}
