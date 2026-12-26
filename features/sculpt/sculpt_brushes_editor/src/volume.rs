use editor_api::ui_kit::Icon;
use glam::Vec3;
use sculpt_editor_types::{BrushFamily, SculptBrushKind, SculptDefaults};
use sculpt_types::{Dab, Reach, SculptSample};

const FAMILY: BrushFamily = BrushFamily {
    id: "sculpt.volume",
    label: "Add volume",
    order: 0,
};

/// The brushes that add volume.
pub const ALL: [SculptBrushKind; 1] = [SculptBrushKind {
    id: "sculpt.draw",
    label: "Draw relief",
    help: "Raises or digs",
    icon: Icon::Bump,
    family: FAMILY,
    order: 0,
    effect: draw,
    reach: Reach::Below,
    passes: 1,
    settles: false,
    ways: Some(["Raise", "Dig"]),
    defaults: SculptDefaults {
        strength: 0.5,
        spacing: 0.1,
        falloff: "brushes.smooth",
    },
    is_quick: false,
}];

/// Moves everything the way that the surface looks. Weak strengths are the ones that need the most care, so they are
/// further apart.
///
/// # Arguments
///
/// * `dab` - Where the brush is.
fn draw(_: &SculptSample, dab: &Dab) -> Vec3 {
    let height = dab.strength * dab.strength.abs() * dab.share;
    dab.normal * dab.place.radius * height
}
