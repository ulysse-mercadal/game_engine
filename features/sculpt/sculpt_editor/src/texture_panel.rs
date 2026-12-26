use crate::brush_panel::{number_field, switch};
use crate::settings::BrushSettings;
use crate::texture::{BrushTexture, can_follow, has_relief};
use asset_editor_types::{FileChoices, file_field, name_of};
use editor_api::egui::Ui;
use editor_api::ui_kit::{Number, Property, choice, tr, vector};
use editor_api::{FieldKind, FieldLook};
use sculpt_editor_types::SculptBrushKind;
use sculpt_types::{Laying, TextureLook};

/// Id of the kind of files that a texture can be.
const IMAGE: &str = "asset.image";

/// What the user reads for each of them.
const NAMES: [(Laying, &str); 5] = [
    (Laying::View, "Toward the view"),
    (Laying::Surface, "Along the surface"),
    (Laying::Screen, "Fixed on the screen"),
    (Laying::Object, "Fixed on the object"),
    (Laying::Random, "At random"),
];

/// The smallest and the largest size of an image.
const SIZES: [f64; 2] = [0.001, 1000.0];

/// The limits of the numbers of a texture.
pub fn look() -> FieldLook {
    FieldLook::new("texture", "Brush texture")
        .field(FieldLook::new("image", "Image").kind(FieldKind::File(IMAGE)))
        .field(
            FieldLook::new("look", "Look")
                .field(FieldLook::new("size", "Size").limits(SIZES[0], SIZES[1])),
        )
}

/// Lets the user choose the image of a brush, and how it is laid.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `files` - The images to choose from.
/// * `own` - What the user chose for the brush.
pub fn fields(ui: &mut Ui, kind: &SculptBrushKind, files: &FileChoices, own: &mut BrushSettings) {
    let texture = &mut own.texture;
    let label = tr("Image");
    let field = |ui: &mut Ui| file_field(ui, label, Some(&texture.image), IMAGE, files);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        texture.image = chosen;
    }
    if !texture.image.is_empty() {
        let can_follow = can_follow(kind, own.trail.method);
        look_fields(ui, kind, can_follow, &mut texture.look);
    }
}

/// What the block of the texture says while it is closed.
///
/// # Arguments
///
/// * `texture` - What the user chose.
pub fn summary(texture: &BrushTexture) -> String {
    name_of(&texture.image).to_owned()
}

/// How the image is laid.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `kind` - The brush.
/// * `can_follow` - See [`can_follow`].
/// * `look` - What the user chose.
fn look_fields(ui: &mut Ui, kind: &SculptBrushKind, can_follow: bool, look: &mut TextureLook) {
    let label = tr("Put it");
    let names = NAMES.map(|(_, name)| tr(name));
    let current = NAMES.iter().position(|(laying, _)| *laying == look.laying);
    let current = current.map(|index| names[index]);
    let field = |ui: &mut Ui| choice(ui, label, current, &names);
    if let Some(chosen) = Property::new(label).show(ui, field).0 {
        look.laying = NAMES[chosen].0;
    }
    let angle = Number {
        range: -360.0..=360.0,
        decimals: 0,
        speed: 1.0,
        unit: "°",
        ..Number::default()
    };
    number_field(ui, tr("Angle"), &mut look.angle, &angle);
    let is_on_object = look.laying == Laying::Object;
    let goes_along = !is_on_object && look.laying != Laying::Screen;
    if goes_along && can_follow {
        look.follows ^= switch(ui, tr("Follow the stroke"), look.follows);
    }
    if goes_along {
        look.is_random ^= switch(ui, tr("Random angle"), look.is_random);
    }
    size_field(ui, look, if is_on_object { 3 } else { 2 });
    if has_relief(look.laying, kind) {
        look.is_relief ^= switch(ui, tr("Relief on 3 axes"), look.is_relief);
    }
}

/// How large the image is.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `look` - What the user chose.
/// * `axes` - How many sizes count.
fn size_field(ui: &mut Ui, look: &mut TextureLook, axes: usize) {
    let options = Number {
        range: SIZES[0]..=SIZES[1],
        speed: 0.01,
        ..Number::default()
    };
    let label = tr("Size");
    let sizes = look.size.to_array().map(|size| Some(f64::from(size)));
    let field = |ui: &mut Ui| vector(ui, label, &sizes[..axes], &options);
    if let Some((axis, edited)) = Property::new(label).show(ui, field).0 {
        look.size[axis] = edited.value as f32;
    }
}
