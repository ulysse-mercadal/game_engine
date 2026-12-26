use crate::shared::{across, height, rate};
use editor_api::ui_kit::Icon;
use glam::{Quat, Vec3};
use sculpt_editor_types::{
    BrushFamily, OwnSetting, OwnUnit, PlaneUse, SculptBrushKind, SculptDefaults,
};
use sculpt_types::{Dab, Footprint, SculptSample};

/// How far above the surface clay goes each time, in radiuses of the brush.
const CLAY: f32 = 0.5;

const BASE: SculptBrushKind = SculptBrushKind {
    ways: Some(["Raise", "Dig"]),
    can_build_up: true,
    ..SculptBrushKind::new(BrushFamily {
        id: "sculpt.volume",
        label: "Add volume",
        order: 0,
    })
};

/// What clay adds piles up.
const BUILDS_UP: SculptDefaults = SculptDefaults {
    builds_up: true,
    ..SculptDefaults::USUAL
};

const PINCH: OwnSetting = OwnSetting {
    label: "Tightening",
    start: 0.5,
    limits: [0.0, 1.0],
    unit: OwnUnit::Share,
};

/// The brushes that add volume.
pub const ALL: [SculptBrushKind; 10] = [
    SculptBrushKind {
        id: "sculpt.draw",
        label: "Draw relief",
        help: "Raises or digs",
        plane_use: PlaneUse::Normal,
        icon: Icon::Bump,
        effect: |sample, dab| sample.relief.unwrap_or(dab.normal) * height(dab),
        reads_relief: true,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.draw_sharp",
        label: "Draw a sharp line",
        help: "A clean groove or ridge",
        plane_use: PlaneUse::Nothing,
        icon: Icon::DrawSharp,
        effect: |sample, dab| sample.first.normal * height(dab),
        reads_start: true,
        can_build_up: false,
        defaults: SculptDefaults {
            strength: 0.8,
            falloff: "brushes.sharper",
            is_inverted: true,
            ..SculptDefaults::USUAL
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.clay",
        label: "Clay",
        help: "Flattens while it adds",
        icon: Icon::Clay,
        effect: clay,
        defaults: BUILDS_UP,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.clay_strips",
        label: "Strips of clay",
        help: "Square strips",
        icon: Icon::ClayStrips,
        effect: clay,
        footprint: Footprint::Square(0.2),
        defaults: SculptDefaults {
            hardness: 0.5,
            ..BUILDS_UP
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.clay_thumb",
        label: "Thumb of clay",
        help: "Presses clay as a thumb does",
        icon: Icon::ClayThumb,
        effect: |sample, dab| clay(sample, &tilted(dab)),
        defaults: BUILDS_UP,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.layer",
        label: "Layer of clay",
        help: "The same height everywhere",
        plane_use: PlaneUse::Nothing,
        icon: Icon::Layer,
        effect: layer,
        reads_start: true,
        can_build_up: false,
        own: &[OwnSetting {
            label: "Height",
            start: 0.1,
            limits: [0.0, 1000.0],
            unit: OwnUnit::Length,
        }],
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.inflate",
        label: "Swell",
        help: "Pushes along the normals",
        plane_use: PlaneUse::Nothing,
        icon: Icon::Inflate,
        effect: |sample, dab| sample.now.normal * height(dab),
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.blob",
        label: "Ball of clay",
        help: "Swells as a ball",
        plane_use: PlaneUse::Normal,
        icon: Icon::Blob,
        effect: |sample, dab| {
            let outward = across(sample, dab) * dab.own[0] * rate(dab).abs();
            dab.normal * height(dab) + outward
        },
        own: &[OwnSetting {
            label: "Roundness",
            ..PINCH
        }],
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.crease",
        label: "Sharp crease",
        help: "Digs and tightens",
        plane_use: PlaneUse::Normal,
        icon: Icon::Crease,
        effect: crease,
        own: &[PINCH],
        defaults: SculptDefaults {
            strength: 0.8,
            falloff: "brushes.sharper",
            is_inverted: true,
            ..SculptDefaults::USUAL
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.soft_crease",
        label: "Soft crease",
        help: "Digs and softens",
        plane_use: PlaneUse::Normal,
        icon: Icon::SoftCrease,
        effect: crease,
        own: &[PINCH],
        defaults: SculptDefaults {
            strength: 0.8,
            is_inverted: true,
            smoothing: 0.25,
            ..SculptDefaults::USUAL
        },
        ..BASE
    },
];

/// Fills up to a plane that is a little above the surface. What is already above it stays there.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn clay(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let way = dab.strength.signum();
    let above = dab.place.radius * CLAY * dab.strength.abs();
    let missing = above - dab.height(sample.now.position) * way;
    dab.normal * missing.clamp(0.0, dab.place.radius) * way * rate(dab).abs()
}

/// The same brush with a plane that goes up where the brush goes.
///
/// # Arguments
///
/// * `dab` - Where the brush is.
fn tilted(dab: &Dab) -> Dab {
    /// In radians.
    const TILT: f32 = 0.4;
    let is_still = dab.along(dab.place.motion) == Vec3::ZERO;
    let angle = -TILT * dab.strength.signum();
    let turn = match is_still {
        true => Quat::IDENTITY,
        false => Quat::from_axis_angle(dab.left().normalize_or(Vec3::Y), angle),
    };
    Dab {
        normal: turn * dab.normal,
        ..*dab
    }
}

/// Goes up to a height above where the surface was at the start, and not further.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn layer(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let first = &sample.first;
    let way = dab.strength.signum();
    let free = first.normal * dab.free;
    let length = free.length_squared().max(f32::MIN_POSITIVE);
    let done = (sample.now.position - first.position).dot(free) / length * way;
    let missing = (dab.own[0] - done).max(0.0);
    first.normal * missing * way * rate(dab).abs()
}

/// Digs and brings both sides closer.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn crease(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let inward = -across(sample, dab) * dab.own[0] * rate(dab).abs();
    dab.normal * height(dab) + inward
}
