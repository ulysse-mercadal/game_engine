use crate::brush_panel::{level, number_field, switch};
use editor_api::FieldLook;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Number, Property, choice, tr};
use sculpt_editor_types::{PlaneUse, SculptBrushKind};
use sculpt_types::{Facing, Reach, SculptPlane};

/// What the user reads for each of them.
const NAMES: [(Facing, &str); 5] = [
    (Facing::Surface, "Along the surface"),
    (Facing::View, "Toward the view"),
    (Facing::X, "X"),
    (Facing::Y, "Y"),
    (Facing::Z, "Z"),
];

/// How low and how high a plane can be, in radiuses of the brush.
const OFFSETS: [f64; 2] = [-2.0, 2.0];

/// The limits of the numbers of a plane.
pub fn look() -> FieldLook {
    FieldLook::new("plane", "Plane")
        .field(FieldLook::new("offset", "Offset").limits(OFFSETS[0], OFFSETS[1]))
        .field(FieldLook::new("normal_share", "Normal").limits(0.0, 1.0))
        .field(FieldLook::new("middle_share", "Zone").limits(0.0, 1.0))
        .field(FieldLook::new("steadiness", "Steadiness").limits(0.0, 1.0))
}

/// Lets the user change what counts for a brush in its plane.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `plane` - The plane.
pub fn fields(ui: &mut Ui, kind: &SculptBrushKind, plane: &mut SculptPlane) {
    let label = tr("Plane");
    let names = NAMES.map(|(_, name)| tr(name));
    let current = NAMES.iter().position(|(facing, _)| *facing == plane.facing);
    let current = current.map(|index| names[index]);
    let field = |ui: &mut Ui| choice(ui, label, current, &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        plane.facing = NAMES[chosen].0;
    }
    number_field(ui, tr("Normal"), &mut plane.normal_share, &level());
    let has_height = kind.plane_use == PlaneUse::Plane;
    if has_height {
        let offset = Number {
            range: OFFSETS[0]..=OFFSETS[1],
            ..Number::default()
        };
        number_field(ui, tr("Zone"), &mut plane.middle_share, &level());
        number_field(ui, tr("Offset"), &mut plane.offset, &offset);
    }
    if kind.reach == Reach::Start {
        return;
    }
    number_field(ui, tr("Steadiness"), &mut plane.steadiness, &level());
    plane.keeps_normal ^= switch(ui, tr("Normal of the start"), plane.keeps_normal);
    if has_height {
        plane.keeps_middle ^= switch(ui, tr("Height of the start"), plane.keeps_middle);
    }
}
