use crate::brush_panel::{level, number_field, switch};
use crate::filter_settings::Filtered;
use crate::settings::SculptSettings;
use editor_api::FieldLook;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Number, Property, choice, tr};
use engine_api::ResourceMap;
use sculpt_types::{ClothArea, ClothDrive, ClothFeel};

/// What the user reads for each of them.
const NAMES: [(ClothArea, &str); 3] = [
    (ClothArea::Brush, "Around the brush"),
    (ClothArea::Start, "Around the start"),
    (ClothArea::Whole, "The whole mesh"),
];

/// The limits of the numbers of cloth.
pub fn look() -> FieldLook {
    let [lightest, heaviest] = ClothFeel::MASSES.map(f64::from);
    let [shortest, longest] = ClothFeel::REACHES.map(f64::from);
    FieldLook::new("cloth", "Cloth")
        .field(FieldLook::new("mass", "Mass").limits(lightest, heaviest))
        .field(FieldLook::new("damping", "Damping").limits(0.0, 1.0))
        .field(FieldLook::new("memory", "Memory of the shape").limits(0.0, 1.0))
        .field(FieldLook::new("reach", "Reach").limits(shortest, longest))
        .field(FieldLook::new("softness", "Softness of the end").limits(0.0, 1.0))
}

/// Lets the user change what cloth is made of, and how much of it moves.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `drive` - How the brush moves it.
/// * `feel` - The cloth.
pub fn fields(ui: &mut Ui, drive: &ClothDrive, feel: &mut ClothFeel) {
    let label = tr("Zone");
    let names = NAMES.map(|(_, name)| tr(name));
    let current = NAMES.iter().position(|(area, _)| *area == feel.area);
    let current = current.map(|index| names[index]);
    let field = |ui: &mut Ui| choice(ui, label, current, &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        feel.area = NAMES[chosen].0;
    }
    if feel.area != ClothArea::Whole {
        number_field(
            ui,
            tr("Reach"),
            &mut feel.reach,
            &between(ClothFeel::REACHES),
        );
        number_field(ui, tr("Softness of the end"), &mut feel.softness, &level());
    }
    matter_fields(ui, *drive == ClothDrive::Push, feel);
}

/// Lets the user change what cloth is made of.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `is_pushed` - Whether something pushes it, as its mass only counts then.
/// * `feel` - The cloth.
pub fn matter_fields(ui: &mut Ui, is_pushed: bool, feel: &mut ClothFeel) {
    if is_pushed {
        number_field(ui, tr("Mass"), &mut feel.mass, &between(ClothFeel::MASSES));
    }
    number_field(ui, tr("Damping"), &mut feel.damping, &level());
    number_field(ui, tr("Memory of the shape"), &mut feel.memory, &level());
    feel.pins_border ^= switch(ui, tr("Hold the borders"), feel.pins_border);
}

/// What the user can choose between two numbers.
///
/// # Arguments
///
/// * `limits` - The numbers.
fn between(limits: [f32; 2]) -> Number {
    let [least, most] = limits.map(f64::from);
    Number {
        range: least..=most,
        speed: 0.01,
        ..Number::default()
    }
}

/// What a filter moves cloth with.
///
/// # Arguments
///
/// * `cloth` - What an action asks for. `None` for what the user chose.
/// * `session` - Knows what they chose.
pub fn chosen(cloth: Option<ClothFeel>, session: &ResourceMap) -> ClothFeel {
    let settings = session.get::<SculptSettings>();
    let own = || settings.map_or(ClothFeel::USUAL, |it| it.filter(Filtered::Cloth).cloth);
    cloth.unwrap_or_else(own)
}
