use crate::border::{self, Change};
use crate::pose;
use crate::shared::{across, rate};
use editor_api::ui_kit::Icon;
use glam::Vec3;
use mesh_tools_types::random_bumps;
use sculpt_editor_types::{
    BrushFamily, OwnSetting, OwnUnit, PlaneUse, SculptBrushKind, SculptDefaults,
};
use sculpt_types::{
    Cloth, ClothArea, ClothDrive, ClothFeel, Dab, Footprint, GripInput, Gripped, Reach,
    SculptSample,
};

const BASE: SculptBrushKind = SculptBrushKind {
    plane_use: PlaneUse::Normal,
    cloth: Some(Cloth {
        drive: ClothDrive::Push,
        feel: ClothFeel::USUAL,
    }),
    ..SculptBrushKind::new(BrushFamily {
        id: "sculpt.cloth",
        label: "Cloth",
        order: 80,
    })
};

/// Those that hold what they touched first.
const HOLDS: SculptBrushKind = SculptBrushKind {
    reach: Reach::Start,
    plane_use: PlaneUse::Nothing,
    cloth: Some(Cloth {
        drive: ClothDrive::Hold,
        feel: ClothFeel {
            area: ClothArea::Start,
            ..ClothFeel::USUAL
        },
    }),
    defaults: SculptDefaults {
        strength: 1.0,
        ..SculptDefaults::USUAL
    },
    ..BASE
};

/// Those that hold a limb.
const LIMBS: SculptBrushKind = SculptBrushKind {
    icon: Icon::Bone,
    grip: Some(limb),
    ..HOLDS
};

/// The brushes that move the surface as cloth.
pub const ALL: [SculptBrushKind; 13] = [
    SculptBrushKind {
        id: "sculpt.cloth_drag",
        label: "Drag cloth",
        help: "Takes the cloth along the stroke",
        icon: Icon::Pull,
        needs_motion: true,
        plane_use: PlaneUse::Nothing,
        effect: |_, dab| dab.place.motion * dab.strength,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.cloth_push",
        label: "Push cloth",
        help: "Pushes the cloth inward",
        icon: Icon::Nudge,
        ways: Some(["Push in", "Push out"]),
        effect: |_, dab| -dab.normal * speed(dab),
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.cloth_grab",
        label: "Grab cloth",
        help: "Moves the area, the rest folds",
        icon: Icon::Grab,
        effect: |_, dab| dab.place.drag * dab.strength,
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.cloth_grab_flat",
        label: "Grab cloth flat",
        help: "Moves all that is in the circle",
        icon: Icon::GrabFlat,
        effect: |_, dab| dab.place.drag * dab.strength,
        footprint: Footprint::Circle,
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.cloth_grab_random",
        label: "Grab cloth at random",
        help: "Holds some places more than others",
        icon: Icon::Randomize,
        effect: |sample, dab| {
            let size = dab.place.radius * dab.own[0].max(f32::MIN_POSITIVE);
            let offset = dab.turn.transpose() * (sample.now.position - dab.place.center);
            dab.place.drag * dab.strength * random_bumps(offset / size)
        },
        own: &[OwnSetting {
            label: "Size of the folds",
            start: 0.3,
            limits: [0.05, 1.0],
            unit: OwnUnit::Share,
        }],
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.cloth_gather",
        label: "Gather cloth",
        help: "Brings the cloth to a point",
        icon: Icon::Gather,
        plane_use: PlaneUse::Nothing,
        ways: Some(["Bring closer", "Spread"]),
        effect: |sample, dab| {
            let offset = dab.place.center - sample.now.position;
            offset / dab.place.radius * speed(dab)
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.cloth_fold",
        label: "Fold cloth",
        help: "Makes folds along the stroke",
        icon: Icon::Pinch,
        needs_motion: true,
        ways: Some(["Bring closer", "Spread"]),
        effect: |sample, dab| -across(sample, dab) / dab.place.radius * speed(dab),
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.cloth_inflate",
        label: "Inflate cloth",
        help: "Fills the cloth with air",
        icon: Icon::Inflate,
        plane_use: PlaneUse::Nothing,
        ways: Some(["Inflate", "Deflate"]),
        effect: |sample, dab| sample.now.normal * speed(dab),
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.cloth_grow",
        label: "Enlarge cloth",
        help: "Adds cloth, which folds",
        icon: Icon::Spread,
        plane_use: PlaneUse::Nothing,
        ways: Some(["Enlarge", "Shrink"]),
        cloth: Some(Cloth {
            drive: ClothDrive::Grow,
            feel: ClothFeel::USUAL,
        }),
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.cloth_stretch",
        label: "Stretch cloth",
        help: "Stretches or moves a limb",
        icon: Icon::Scale,
        ways: Some(["Stretch the limb", "Move the limb"]),
        effect: stretch,
        ..LIMBS
    },
    SculptBrushKind {
        id: "sculpt.cloth_bend",
        label: "Bend cloth",
        help: "Bends or twists a limb",
        ways: Some(["Bend the limb", "Twist the limb"]),
        effect: pose::turn,
        ..LIMBS
    },
    SculptBrushKind {
        id: "sculpt.cloth_bend_border",
        label: "Bend a border",
        help: "Bends a whole open border",
        icon: Icon::Border,
        plane_use: PlaneUse::Normal,
        effect: |sample, dab| border::changed(sample, dab, Change::Bend),
        grip: Some(|input| border::held(input, Change::Bend)),
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.cloth_twist_border",
        label: "Twist a border",
        help: "Turns a whole open border",
        icon: Icon::Twist,
        plane_use: PlaneUse::Normal,
        effect: |sample, dab| border::changed(sample, dab, Change::Twist),
        grip: Some(|input| border::held(input, Change::Twist)),
        ..HOLDS
    },
];

/// How fast a push makes the cloth go this time.
///
/// # Arguments
///
/// * `dab` - Where the brush is.
fn speed(dab: &Dab) -> f32 {
    /// How fast at most, as a part of the size of the brush.
    const FASTEST: f32 = 0.5;
    rate(dab) * dab.place.radius * FASTEST
}

/// Holds a limb with a joint as soft as a user first finds it.
///
/// # Arguments
///
/// * `input` - Where the brush is.
fn limb(input: &GripInput) -> Vec<Gripped> {
    pose::grip(&GripInput {
        own: pose::OWN.map(|setting| setting.start),
        ..*input
    })
}

/// Makes a limb longer or shorter from its joint, or moves all of it for the opposite.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn stretch(sample: &SculptSample, dab: &Dab) -> Vec3 {
    if dab.strength < 0.0 {
        return dab.place.drag * -dab.strength;
    }
    let (center, axis) = (sample.hinge.center, sample.hinge.axis);
    let whole = (dab.place.center - center).dot(axis);
    if whole <= f32::MIN_POSITIVE {
        return Vec3::ZERO;
    }
    let share = (sample.now.position - center).dot(axis) / whole;
    axis * (dab.place.drag.dot(axis) * share * dab.strength)
}
