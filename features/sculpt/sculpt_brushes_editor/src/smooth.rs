use editor_api::ui_kit::Icon;
use sculpt_editor_types::{BrushFamily, SculptBrushKind, SculptDefaults};
use sculpt_types::Reach;

const FAMILY: BrushFamily = BrushFamily {
    id: "sculpt.smooth",
    label: "Smooth and flatten",
    order: 10,
};

/// The brushes that remove relief.
pub const ALL: [SculptBrushKind; 1] = [SculptBrushKind {
    id: "sculpt.smooth",
    label: "Smooth out",
    help: "Softens bumps",
    icon: Icon::Smooth,
    family: FAMILY,
    order: 0,
    effect: |sample, dab| (sample.around - sample.position) * dab.strength,
    reach: Reach::Below,
    passes: 4,
    settles: true,
    ways: None,
    defaults: SculptDefaults {
        strength: 0.5,
        spacing: 0.1,
        falloff: "brushes.smooth",
    },
    is_quick: true,
}];
