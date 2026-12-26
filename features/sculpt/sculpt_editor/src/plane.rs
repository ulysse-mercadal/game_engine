use crate::brush_panel::{level, number_field, switch};
use editor_api::FieldLook;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Number, Property, choice, tr};
use sculpt_types::{Facing, SculptPlane};

/// What the user reads for each of them.
const NAMES: [(Facing, &str); 5] = [
    (Facing::Surface, "Along the surface"),
    (Facing::View, "Toward the view"),
    (Facing::X, "X"),
    (Facing::Y, "Y"),
    (Facing::Z, "Z"),
];

/// The limits of the numbers of a plane.
pub fn look() -> FieldLook {
    FieldLook::new("plane", "Plane")
        .field(FieldLook::new("normal_share", "Normal").limits(0.0, 1.0))
        .field(FieldLook::new("middle_share", "Zone").limits(0.0, 1.0))
        .field(FieldLook::new("steadiness", "Steadiness").limits(0.0, 1.0))
}

/// Lets the user change the plane of a brush.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `plane` - The plane.
pub fn fields(ui: &mut Ui, plane: &mut SculptPlane) {
    let label = tr("Plane");
    let names = NAMES.map(|(_, name)| tr(name));
    let current = NAMES.iter().position(|(facing, _)| *facing == plane.facing);
    let current = current.map(|index| names[index]);
    let field = |ui: &mut Ui| choice(ui, label, current, &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        plane.facing = NAMES[chosen].0;
    }
    let offset = Number {
        range: -2.0..=2.0,
        ..Number::default()
    };
    number_field(ui, tr("Offset"), &mut plane.offset, &offset);
    number_field(ui, tr("Normal"), &mut plane.normal_share, &level());
    number_field(ui, tr("Zone"), &mut plane.middle_share, &level());
    number_field(ui, tr("Steadiness"), &mut plane.steadiness, &level());
    let keeps = [
        ("Normal of the start", &mut plane.keeps_normal),
        ("Height of the start", &mut plane.keeps_middle),
    ];
    for (name, is_on) in keeps {
        *is_on ^= switch(ui, tr(name), *is_on);
    }
}
