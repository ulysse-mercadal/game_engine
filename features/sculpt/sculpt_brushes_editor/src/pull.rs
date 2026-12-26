use editor_api::ui_kit::Icon;
use sculpt_editor_types::{BrushFamily, SculptBrushKind, SculptDefaults};
use sculpt_types::Reach;

const FAMILY: BrushFamily = BrushFamily {
    id: "sculpt.pull",
    label: "Pull and twist",
    order: 20,
};

/// The brushes that take the surface along.
pub const ALL: [SculptBrushKind; 1] = [SculptBrushKind {
    id: "sculpt.grab",
    label: "Grab",
    help: "Moves the area",
    icon: Icon::Grab,
    family: FAMILY,
    order: 0,
    effect: |_, dab| dab.place.drag * dab.strength,
    reach: Reach::Start,
    passes: 1,
    settles: false,
    ways: None,
    defaults: SculptDefaults {
        strength: 1.0,
        spacing: 0.1,
        falloff: "brushes.smooth",
    },
    is_quick: false,
}];
