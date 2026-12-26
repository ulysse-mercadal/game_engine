use crate::shared::rate;
use editor_api::ui_kit::Icon;
use sculpt_editor_types::{BrushFamily, PlaneUse, SculptBrushKind, SculptDefaults};

const BASE: SculptBrushKind = SculptBrushKind {
    plane_use: PlaneUse::Nothing,
    ..SculptBrushKind::new(BrushFamily {
        id: "sculpt.mark",
        label: "Protect",
        order: 60,
    })
};

/// The brushes that choose what the others leave as it is.
pub const ALL: [SculptBrushKind; 2] = [
    SculptBrushKind {
        id: "sculpt.mask",
        label: "Mask",
        help: "Protects from the other brushes",
        icon: Icon::Mask,
        mask: Some(|_, dab| rate(dab)),
        ways: Some(["Protect", "Release"]),
        defaults: SculptDefaults {
            strength: 1.0,
            ..SculptDefaults::USUAL
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.smooth_mask",
        label: "Soften",
        help: "Softens the border of the mask",
        icon: Icon::Smooth,
        mask: Some(|sample, dab| (sample.around - sample.now) * dab.strength),
        is_quick: true,
        ..BASE
    },
];
