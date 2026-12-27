use crate::relief;
use crate::shared::{rate, to_goal};
use editor_api::ui_kit::Icon;
use sculpt_editor_types::{BrushFamily, DetailUse, PlaneUse, SculptBrushKind, SculptDefaults};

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

/// The brushes that change the faces, or only the details over them.
pub const ALL: [SculptBrushKind; 5] = [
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
    SculptBrushKind {
        id: "sculpt.erase_relief",
        label: "Erase the relief",
        help: "Removes the details of the levels",
        icon: Icon::EraseRelief,
        detail: DetailUse::Never,
        effect: to_goal,
        goal: Some(relief::erase),
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.smear_relief",
        label: "Smear the relief",
        help: "Drags the details of the levels along",
        icon: Icon::SmearRelief,
        detail: DetailUse::Never,
        needs_motion: true,
        effect: |sample, dab| {
            let motion = sample.goal.map(|goal| goal - sample.now.position);
            motion.unwrap_or_default() * dab.strength.min(1.0)
        },
        goal: Some(relief::smear),
        passes: relief::PASSES,
        defaults: SculptDefaults {
            strength: 1.0,
            ..SculptDefaults::USUAL
        },
        ..BASE
    },
];
