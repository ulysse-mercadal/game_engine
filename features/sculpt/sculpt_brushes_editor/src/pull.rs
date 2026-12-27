use crate::shared::{across, rate, to_goal};
use crate::{border, pose, project};
use editor_api::ui_kit::Icon;
use glam::{Quat, Vec3};
use sculpt_editor_types::{
    BrushFamily, OwnSetting, OwnUnit, PlaneUse, SculptBrushKind, SculptDefaults,
};
use sculpt_types::{Dab, Footprint, Reach, SculptSample};

const BASE: SculptBrushKind = SculptBrushKind {
    defaults: SculptDefaults {
        strength: 1.0,
        ..SculptDefaults::USUAL
    },
    ..SculptBrushKind::new(BrushFamily {
        id: "sculpt.pull",
        label: "Pull and twist",
        order: 20,
    })
};

const HOLDS: SculptBrushKind = SculptBrushKind {
    reach: Reach::Start,
    ..BASE
};

/// How much the surface gets thinner when it is stretched, as rubber does.
const VOLUME: OwnSetting = OwnSetting {
    label: "Kept volume",
    start: 0.8,
    limits: [0.0, 1.0],
    unit: OwnUnit::Share,
};

/// The brushes that take the surface along.
pub const ALL: [SculptBrushKind; 14] = [
    SculptBrushKind {
        id: "sculpt.grab",
        label: "Grab",
        help: "Moves the area",
        plane_use: PlaneUse::Nothing,
        icon: Icon::Grab,
        effect: |_, dab| dab.place.drag * dab.strength,
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.grab_flat",
        label: "Grab flat",
        help: "Moves all that is in the circle",
        plane_use: PlaneUse::Nothing,
        icon: Icon::GrabFlat,
        effect: |_, dab| dab.place.drag * dab.strength,
        footprint: Footprint::Circle,
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.grab_silhouette",
        label: "Silhouette",
        help: "Leaves the other side",
        plane_use: PlaneUse::Normal,
        icon: Icon::GrabSilhouette,
        effect: |sample, dab| {
            let drag = dab.place.drag;
            let facing = dab.normal * drag.dot(dab.normal).signum();
            drag * sample.now.normal.dot(facing).max(0.0) * dab.strength
        },
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.grab_elastic",
        label: "Elastic grab",
        help: "Moves and keeps the volume",
        plane_use: PlaneUse::Nothing,
        icon: Icon::GrabElastic,
        effect: |sample, dab| stretched(sample, dab, dab.place.drag),
        footprint: Footprint::Wide(4.0),
        own: &[VOLUME],
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.snake",
        label: "Snake",
        help: "Stretches a tip",
        plane_use: PlaneUse::Nothing,
        icon: Icon::Snake,
        effect: |sample, dab| {
            let step = dab.place.motion.length() / dab.place.radius.max(f32::MIN_POSITIVE);
            let offset = sample.now.position - dab.place.center;
            let ahead = dab.place.motion.normalize_or_zero();
            let inward = ahead * offset.dot(ahead) - offset;
            (dab.place.motion + inward * step.min(1.0) * dab.own[0]) * dab.strength
        },
        reach: Reach::Along,
        own: &[OwnSetting {
            label: "Tightening",
            start: 0.5,
            limits: [0.0, 1.0],
            unit: OwnUnit::Share,
        }],
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.soft_snake",
        label: "Elastic snake",
        help: "Stretches and keeps the volume",
        plane_use: PlaneUse::Nothing,
        icon: Icon::SoftSnake,
        effect: |sample, dab| stretched(sample, dab, dab.place.motion),
        reach: Reach::Along,
        footprint: Footprint::Wide(3.0),
        own: &[VOLUME],
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.pull",
        label: "Pull",
        help: "Pulls the surface",
        plane_use: PlaneUse::Nothing,
        icon: Icon::Pull,
        effect: |_, dab| dab.place.motion * dab.strength,
        reach: Reach::Along,
        defaults: SculptDefaults {
            falloff: "brushes.sharp",
            smoothing: 0.2,
            ..BASE.defaults
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.nudge",
        label: "Push",
        help: "Pushes along the stroke",
        plane_use: PlaneUse::Normal,
        icon: Icon::Nudge,
        needs_motion: true,
        effect: |_, dab| {
            let motion = dab.along(dab.place.motion);
            motion.clamp_length_max(dab.place.radius) * dab.strength
        },
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.thumb",
        label: "Thumb",
        help: "Spreads in one direction",
        plane_use: PlaneUse::Normal,
        icon: Icon::Thumb,
        effect: |_, dab| dab.along(dab.place.drag) * dab.strength,
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.pose",
        label: "Pose",
        help: "Bends a limb at its joint",
        plane_use: PlaneUse::Nothing,
        icon: Icon::Bone,
        effect: pose::turn,
        grip: Some(pose::grip),
        ways: Some(["Bend the limb", "Twist the limb"]),
        own: &pose::OWN,
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.border",
        label: "Open border",
        help: "Changes a whole open border",
        plane_use: PlaneUse::Normal,
        icon: Icon::Border,
        effect: border::change,
        grip: Some(border::grip),
        own: &border::OWN,
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.twist",
        label: "Twist around",
        help: "Turns in place",
        plane_use: PlaneUse::Normal,
        icon: Icon::Twist,
        effect: twist,
        ..HOLDS
    },
    SculptBrushKind {
        id: "sculpt.pinch",
        label: "Tighten",
        help: "Brings closer or spreads",
        plane_use: PlaneUse::Normal,
        icon: Icon::Pinch,
        effect: |sample, dab| -across(sample, dab) * rate(dab),
        ways: Some(["Bring closer", "Spread"]),
        defaults: SculptDefaults::USUAL,
        ..BASE
    },
    SculptBrushKind {
        id: "sculpt.project",
        label: "Project on the objects",
        help: "Lays the surface on the other objects",
        plane_use: PlaneUse::Normal,
        icon: Icon::Project,
        effect: to_goal,
        goal: Some(project::others),
        own: &project::OWN,
        ..BASE
    },
];

/// Turns around the normal of the brush. The weight changes the angle, for the surface not to shrink on the way.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
fn twist(sample: &SculptSample, dab: &Dab) -> Vec3 {
    if dab.normal == Vec3::ZERO {
        return Vec3::ZERO;
    }
    let angle = dab.turn_around(dab.normal) * dab.strength * sample.weight;
    let offset = sample.now.position - dab.place.center;
    let turned = Quat::from_axis_angle(dab.normal, angle) * offset;
    (turned - offset) / sample.weight
}

/// Moves the surface as something elastic that is pulled at the center of the brush.
///
/// This is the difference of two regularized Kelvinlets, from "Regularized Kelvinlets: Sculpting Brushes based on
/// Fundamental Solutions of Elasticity" (de Goes and James, 2017), made to move the center by `by`.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
/// * `by` - How far its center goes.
fn stretched(sample: &SculptSample, dab: &Dab, by: Vec3) -> Vec3 {
    /// How much larger the second one is.
    const SECOND: f32 = 2.0;
    let ratio = dab.own[0].clamp(0.0, 1.0) / 2.0;
    let thinning = 1.0 / (4.0 * (1.0 - ratio));
    let offset = sample.now.position - dab.place.center;
    let one = |size: f32| {
        let far = (offset.length_squared() + size * size).sqrt();
        let along = (1.0 - thinning) / far + size * size / (2.0 * far.powi(3));
        by * along + offset * (offset.dot(by) * thinning / far.powi(3))
    };
    let size = dab.place.radius.max(f32::MIN_POSITIVE);
    let at_center = (1.5 - thinning) / size * (1.0 - 1.0 / SECOND);
    (one(size) - one(size * SECOND)) / at_center * dab.strength
}
