use crate::limb::Limb;
use crate::walk::{middle_of, walk};
use glam::{Quat, Vec3};
use sculpt_editor_types::{OwnSetting, OwnUnit};
use sculpt_types::{Dab, GripInput, Gripped, Hinge, SculptSample};

/// How far from the brush the middle of a joint has to be to count at all, then to count alone, in radiuses.
const FAR: [f32; 2] = [0.25, 0.6];

/// What the user chooses about the joint.
pub const OWN: [OwnSetting; 2] = [
    OwnSetting {
        label: "Softness of the joint",
        start: 0.5,
        limits: [0.0, 1.0],
        unit: OwnUnit::Share,
    },
    OwnSetting {
        label: "Offset of the joint",
        start: 0.0,
        limits: [0.0, 1.0],
        unit: OwnUnit::Share,
    },
];

/// Holds a limb: what is around the brush, and all that is beyond it. Around the joint, it goes softly to the body.
///
/// # Arguments
///
/// * `input` - Where the brush is.
pub fn grip(input: &GripInput) -> Vec<Gripped> {
    let GripInput {
        surface,
        center,
        radius,
        own: [softness, _],
    } = *input;
    let Some(first) = surface.nearest(center, radius) else {
        return Vec::new();
    };
    let limb = Limb::new(surface, first, center, radius);
    let hinge = hinge(input, first, &limb);
    let band = softness * radius / 2.0;
    let bent = match band > 0.0 {
        true => walk(surface, &limb.joint, band),
        false => Default::default(),
    };
    let whole = limb.near.iter().chain(&limb.beyond).copied();
    let whole = whole.filter(|vertex| !bent.contains_key(vertex));
    let mut soft: Vec<_> = bent.iter().map(|(vertex, way)| (*vertex, *way)).collect();
    soft.sort_unstable_by_key(|(vertex, _)| *vertex);
    let soft = soft.into_iter().map(|(vertex, way)| {
        let away = way / band / 2.0;
        (vertex, 0.5 + if limb.has(vertex) { -away } else { away })
    });
    let all = whole.map(|vertex| (vertex, 0.0)).chain(soft);
    let all = all.map(|(vertex, distance)| Gripped {
        vertex,
        distance,
        hinge,
    });
    all.collect()
}

/// Where the joint of a limb is: in the middle of where it meets the body. On a flat place, that is too close to the brush,
/// and it is below it.
///
/// # Arguments
///
/// * `input` - Where the brush is.
/// * `first` - The vertex below it.
/// * `limb` - What it holds.
fn hinge(input: &GripInput, first: u32, limb: &Limb) -> Hinge {
    let GripInput {
        surface,
        center,
        radius,
        own: [_, offset],
    } = *input;
    let normal = surface.normal(first);
    let below = center - normal * radius;
    let is_joint = |vertex: &u32| limb.joint.binary_search(vertex).is_ok();
    let beside = |vertex| surface.visible_neighbors(vertex);
    let joint = middle_of(surface, &limb.joint, |vertex| {
        beside(vertex).filter(is_joint)
    });
    let joint = joint.unwrap_or(below);
    let [closest, farthest] = FAR.map(|share| share * radius);
    let share = (joint.distance(center) - closest) / (farthest - closest);
    let share = share.clamp(0.0, 1.0);
    let middle = middle_of(surface, &limb.near, beside).unwrap_or(center);
    let along = (middle - joint).normalize_or(normal);
    let ahead = normal.lerp(along, share).normalize_or(normal);
    Hinge {
        center: below.lerp(joint, share) - ahead * offset * radius,
        axis: ahead,
        ahead,
    }
}

/// Turns a limb around its joint, toward the brush, or around itself for the opposite.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
pub fn turn(sample: &SculptSample, dab: &Dab) -> Vec3 {
    let Hinge { center, axis, .. } = sample.hinge;
    let share = sample.weight * dab.strength.abs();
    let turn = if dab.strength < 0.0 {
        Quat::from_axis_angle(axis, dab.turn_around(axis) * share)
    } else {
        let arm = dab.place.center - center;
        let goal = (arm + dab.place.drag).normalize_or(axis);
        let whole = Quat::from_rotation_arc(arm.normalize_or(axis), goal);
        Quat::IDENTITY.slerp(whole, share)
    };
    let offset = sample.now.position - center;
    (turn * offset - offset) / sample.weight
}
