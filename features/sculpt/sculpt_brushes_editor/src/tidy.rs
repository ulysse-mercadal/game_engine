use crate::shared::rate;
use editor_api::ui_kit::Icon;
use sculpt_editor_types::{BrushFamily, DetailUse, PlaneUse, SculptBrushKind};

const BASE: SculptBrushKind = SculptBrushKind {
    plane_use: PlaneUse::Nothing,
    ..SculptBrushKind::new(BrushFamily {
        id: "sculpt.tidy",
        label: "Tidy the mesh",
        order: 50,
    })
};

const SLIDES: SculptBrushKind = SculptBrushKind {
    plane_use: PlaneUse::Normal,
    detail: DetailUse::Never,
    slides: true,
    ..BASE
};

/// The brushes that change the faces and leave the shape as it is.
pub const ALL: [SculptBrushKind; 3] = [
    SculptBrushKind {
        id: "sculpt.density",
        label: "Density",
        help: "Adds or removes triangles",
        icon: Icon::Grid,
        detail: DetailUse::Only,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.slide",
        label: "Slide along",
        help: "Slides the faces along the shape",
        icon: Icon::SlideFaces,
        needs_motion: true,
        effect: |_, dab| {
            let motion = dab.along(dab.place.motion);
            motion.clamp_length_max(dab.place.radius) * dab.strength
        },
        ..SLIDES
    },
    SculptBrushKind {
        id: "sculpt.gather",
        label: "Gather",
        help: "Brings the edges closer",
        icon: Icon::Gather,
        effect: |sample, dab| {
            let offset = sample.now.position - dab.place.center;
            -dab.along(offset) * rate(dab)
        },
        ways: Some(["Bring closer", "Spread"]),
        ..SLIDES
    },
];
