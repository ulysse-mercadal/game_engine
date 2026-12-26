use crate::shared::rate;
use editor_api::ui_kit::Icon;
use glam::Vec3;
use sculpt_editor_types::{
    BrushFamily, DetailUse, OwnSetting, OwnUnit, PlaneUse, SculptBrushKind, SculptDefaults,
};
use sculpt_types::{Dab, SculptPlane, SculptSample, smooth};

const BASE: SculptBrushKind = SculptBrushKind::new(BrushFamily {
    id: "sculpt.smooth",
    label: "Smooth and flatten",
    order: 10,
});

/// For the brushes that bring everything to a plane: a plane that only follows the center leans more each time.
const FLAT: SculptDefaults = SculptDefaults {
    plane: SculptPlane {
        normal_share: 1.0,
        middle_share: 1.0,
        ..SculptPlane::USUAL
    },
    ..SculptDefaults::USUAL
};

const DEPTH: OwnSetting = OwnSetting {
    label: "Depth",
    start: 0.5,
    limits: [0.0, 2.0],
    unit: OwnUnit::Share,
};

/// The brushes that remove relief.
pub const ALL: [SculptBrushKind; 8] = [
    SculptBrushKind {
        id: "sculpt.smooth",
        label: "Smooth out",
        help: "Softens bumps",
        icon: Icon::Smooth,
        effect: smooth,
        detail: DetailUse::Never,
        plane_use: PlaneUse::Nothing,
        passes: 4,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.sharpen",
        label: "Accentuate",
        help: "Makes details stronger",
        icon: Icon::Sharpen,
        effect: |sample, dab| (sample.first.position - sample.first.around) * rate(dab),
        reads_start: true,
        plane_use: PlaneUse::Nothing,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.flatten",
        label: "Flatten the surface",
        help: "Brings back to a plane",
        icon: Icon::Flatten,
        effect: |sample, dab| toward_plane(sample, dab, f32::NEG_INFINITY..f32::INFINITY),
        ways: Some(["Flatten", "Move away"]),
        defaults: FLAT,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.scrape",
        label: "Scrape",
        help: "Removes what sticks out",
        icon: Icon::Scrape,
        effect: one_side,
        ways: Some(["Scrape", "Fill in"]),
        defaults: FLAT,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.fill",
        label: "Fill in",
        help: "Fills hollows",
        icon: Icon::FillHollow,
        effect: |sample, dab| one_side(sample, &opposite(dab)),
        ways: Some(["Fill in", "Scrape"]),
        defaults: FLAT,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.two_planes",
        label: "Two planes",
        help: "Makes a ridge",
        icon: Icon::TwoPlanes,
        effect: two_planes,
        own: &[OwnSetting {
            label: "Angle",
            start: 60.0,
            limits: [0.0, 160.0],
            unit: OwnUnit::Angle,
        }],
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.plateau",
        label: "Plateau",
        help: "Flattens at the height of the start",
        icon: Icon::Plateau,
        effect: |sample, dab| {
            let [above, below] = dab.own.map(|share| share * dab.place.radius);
            toward_plane(sample, dab, -below..above)
        },
        own: &[
            OwnSetting {
                label: "Reach above",
                ..DEPTH
            },
            OwnSetting {
                label: "Reach below",
                ..DEPTH
            },
        ],
        defaults: SculptDefaults {
            hardness: 0.5,
            plane: SculptPlane {
                keeps_middle: true,
                keeps_normal: true,
                ..SculptPlane::USUAL
            },
            ..SculptDefaults::USUAL
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.trim",
        label: "Trim",
        help: "Cuts at a plane",
        icon: Icon::Trim,
        effect: |sample, dab| toward_plane(sample, dab, 0.0..dab.own[0] * dab.place.radius),
        own: &[DEPTH],
        defaults: SculptDefaults {
            strength: 1.0,
            hardness: 0.7,
            ..FLAT
        },
        ..BASE
    },
];

/// Brings a vertex to the plane of the brush, or away from it.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
/// * `heights` - How high above the plane a vertex has to be.
fn toward_plane(sample: &SculptSample, dab: &Dab, heights: std::ops::Range<f32>) -> Vec3 {
    let height = dab.height(sample.now.position);
    match heights.contains(&height) {
        true => dab.normal * -height * rate(dab),
        false => Vec3::ZERO,
    }
}

/// Lowers what is above the plane, or raises what is below it for the opposite effect.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn one_side(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let same = Dab {
        strength: dab.strength.abs(),
        ..*dab
    };
    let heights = match dab.strength >= 0.0 {
        true => 0.0..f32::INFINITY,
        false => f32::NEG_INFINITY..0.0,
    };
    toward_plane(sample, &same, heights)
}

/// The same brush that does the opposite.
///
/// # Arguments
///
/// * `dab` - Where the brush is.
fn opposite(dab: &Dab) -> Dab {
    Dab {
        strength: -dab.strength,
        ..*dab
    }
}

/// Lowers what is above a roof whose ridge follows the brush.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn two_planes(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let aside = (sample.now.position - dab.place.center)
        .dot(dab.left())
        .abs();
    let slope = (dab.own[0] / 2.0).tan();
    let above = dab.height(sample.now.position) + aside * slope;
    dab.normal * -above.max(0.0) * rate(dab)
}
