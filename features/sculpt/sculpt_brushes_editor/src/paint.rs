use editor_api::ui_kit::Icon;
use glam::Vec4;
use sculpt_editor_types::{
    BrushFamily, DetailUse, OwnSetting, OwnUnit, PlaneUse, SculptBrushKind, SculptDefaults,
};
use sculpt_types::{ColorSample, Dab, Footprint, Laid, Mark, PaintInput, Toward};

/// How much of the color that a wet brush took along stays in it each time.
const KEPT: f32 = 0.8;

/// How many vertices a color can go over each time that the brush drags it.
const SMEAR_PASSES: u32 = 4;

/// How round the corners of a square brush are.
const CORNERS: f32 = 0.1;

const BASE: SculptBrushKind = SculptBrushKind {
    plane_use: PlaneUse::Nothing,
    detail: DetailUse::Never,
    with_shift: "sculpt.blur",
    ..SculptBrushKind::new(BrushFamily {
        id: "sculpt.paint",
        label: "Paint",
        order: 70,
    })
};

const PAINT: SculptBrushKind = SculptBrushKind {
    icon: Icon::Brush,
    mark: Some(Mark::Paint(paint)),
    uses_color: true,
    ways: Some(["First color", "Second color"]),
    own: &[
        FLOW,
        OwnSetting {
            label: "Wet paint",
            start: 0.0,
            ..FLOW
        },
    ],
    defaults: SOFT,
    ..BASE
};

const BLEND: SculptBrushKind = SculptBrushKind {
    icon: Icon::Blend,
    mark: Some(Mark::Paint(blend)),
    own: &[
        FLOW,
        OwnSetting {
            label: "Color taken along",
            start: 0.8,
            ..FLOW
        },
    ],
    defaults: SOFT,
    ..BASE
};

const FLOW: OwnSetting = OwnSetting {
    label: "Flow",
    start: 0.5,
    limits: [0.0, 1.0],
    unit: OwnUnit::Share,
};

const SOFT: SculptDefaults = SculptDefaults {
    strength: 1.0,
    ..SculptDefaults::USUAL
};

const HARD: SculptDefaults = SculptDefaults {
    hardness: 0.9,
    ..SOFT
};

/// The brushes that change the color of the surface.
pub const ALL: [SculptBrushKind; 9] = [
    SculptBrushKind {
        id: "sculpt.paint_soft",
        label: "Soft paint",
        help: "Covers with a soft border",
        ..PAINT
    },
    SculptBrushKind {
        id: "sculpt.paint_hard",
        label: "Hard paint",
        help: "Covers with a clean border",
        defaults: HARD,
        ..PAINT
    },
    SculptBrushKind {
        id: "sculpt.paint_square",
        label: "Square paint",
        help: "Covers with a flat brush",
        footprint: Footprint::Square(CORNERS),
        defaults: HARD,
        ..PAINT
    },
    SculptBrushKind {
        id: "sculpt.airbrush",
        label: "Airbrush",
        help: "Covers little by little",
        icon: Icon::Spray,
        defaults: SculptDefaults {
            goes_on: true,
            ..SOFT
        },
        own: &[
            OwnSetting {
                start: 0.05,
                ..FLOW
            },
            OwnSetting {
                label: "Wet paint",
                start: 0.0,
                ..FLOW
            },
        ],
        ..PAINT
    },
    SculptBrushKind {
        id: "sculpt.blend_soft",
        label: "Soft blend",
        help: "Mixes the colors that are there",
        ..BLEND
    },
    SculptBrushKind {
        id: "sculpt.blend_hard",
        label: "Hard blend",
        help: "Mixes them with a clean border",
        defaults: HARD,
        ..BLEND
    },
    SculptBrushKind {
        id: "sculpt.blend_square",
        label: "Square blend",
        help: "Mixes them with a flat brush",
        footprint: Footprint::Square(CORNERS),
        defaults: HARD,
        ..BLEND
    },
    SculptBrushKind {
        id: "sculpt.blur",
        label: "Blur the colors",
        help: "Makes the colors softer",
        icon: Icon::Blur,
        mark: Some(Mark::Color(blur)),
        passes: 2,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.smear",
        label: "Smear the colors",
        help: "Drags the colors along",
        icon: Icon::Smear,
        mark: Some(Mark::Color(smear)),
        passes: SMEAR_PASSES,
        needs_motion: true,
        defaults: SOFT,
        ..BASE
    },
];

/// Lays the color that the user chose. A wet brush mixes it with what it goes over.
///
/// # Arguments
///
/// * `input` - Where the brush is.
fn paint(input: &PaintInput) -> Laid {
    let [flow, wet] = input.dab.own;
    let taken = input.below.lerp(input.taken, KEPT);
    Laid {
        color: input.chosen.lerp(taken, wet),
        taken,
        flow,
    }
}

/// Lays what it takes from the surface.
///
/// # Arguments
///
/// * `input` - Where the brush is.
fn blend(input: &PaintInput) -> Laid {
    let [flow, kept] = input.dab.own;
    let taken = input.below.lerp(input.taken, kept);
    Laid {
        color: taken,
        taken,
        flow,
    }
}

/// Goes toward the neighbors.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn blur(sample: &ColorSample, dab: &Dab) -> Toward {
    let sum: Vec4 = sample.around.iter().map(|(_, color)| *color).sum();
    toward(sum, sample.around.len() as f32, 1.0, dab)
}

/// Goes toward the neighbors that the brush comes from, as far as it went.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn smear(sample: &ColorSample, dab: &Dab) -> Toward {
    let motion = dab.place.motion;
    let step = motion.length() / SMEAR_PASSES as f32;
    let back = -motion.normalize_or_zero();
    let mut sum = Vec4::ZERO;
    let [mut total, mut length] = [0.0; 2];
    for (way, color) in sample.around {
        let share = way.normalize_or_zero().dot(back).max(0.0);
        sum += *color * share;
        total += share;
        length += way.dot(back).max(0.0) * share;
    }
    let part = step * total / length.max(f32::MIN_POSITIVE);
    toward(sum, total, part, dab)
}

/// Goes to the mean of some colors, or nowhere if there are none.
///
/// # Arguments
///
/// * `sum` - The colors, each one as many times as it counts.
/// * `total` - How many times they do.
/// * `part` - The part of the way to go with the strongest brush.
/// * `dab` - Where the brush is.
fn toward(sum: Vec4, total: f32, part: f32, dab: &Dab) -> Toward {
    let part = part.min(1.0) * dab.strength.abs().min(1.0);
    match total > 0.0 {
        true => Toward {
            color: sum / total,
            part,
        },
        false => Toward::default(),
    }
}
