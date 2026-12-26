use glam::Vec3;
use sculpt_editor_types::{GuardFamily, GuardValue, SculptGuardKind};
use sculpt_types::{Free, GuardEffect, GuardInput, SculptSurface, depth};

/// How deep a vertex is to be fully kept, see [`depth`].
const DEEP: f32 = 0.25;

/// How much further than its limit an angle goes before nothing is sculpted, as a part of it.
const FADE: f32 = 0.25;

/// How far from a border the surface is kept.
const STEPS: GuardValue = GuardValue {
    label: "Steps",
    unit: "",
    limits: [1.0, 20.0],
    start: 1.0,
};

/// How far the surface can turn away.
const LIMIT: GuardValue = GuardValue {
    label: "Limit",
    unit: "°",
    limits: [1.0, 180.0],
    start: 20.0,
};

const START: GuardFamily = family("sculpt.start", 0);
const BORDERS: GuardFamily = family("sculpt.borders", 10);
const RELIEF: GuardFamily = GuardFamily {
    choice: Some("Keep the relief"),
    ..family("sculpt.relief", 20)
};
const FACING: GuardFamily = family("sculpt.facing", 30);

/// What the plugin adds.
pub const ALL: [SculptGuardKind; 8] = [
    guard("sculpt.same_part", "Same part", START, |it| {
        let (surface, mesh) = (it.surface, it.surface.mesh());
        let part = |face: u32| mesh.face(face).vertices().next().map(|it| surface.part(it));
        let own = part(it.face);
        it.faces(|face| part(face) == own)
    }),
    guard("sculpt.same_group", "Same group", START, |it| {
        let own = it.surface.group(it.face);
        it.faces(|face| it.surface.group(face) == own)
    }),
    SculptGuardKind {
        value: Some(STEPS),
        ..guard("sculpt.mesh_borders", "Mesh borders", BORDERS, |it| {
            away(it, |vertex| it.surface.is_on_border(vertex))
        })
    },
    SculptGuardKind {
        value: Some(STEPS),
        ..guard("sculpt.group_borders", "Group borders", BORDERS, |it| {
            away(it, |vertex| it.surface.is_between_groups(vertex))
        })
    },
    guard("sculpt.hollows", "Hollows", RELIEF, |it| {
        it.vertices(|vertex| 1.0 - depth_at(it.surface, vertex) / DEEP)
    }),
    guard("sculpt.bumps", "Bumps", RELIEF, |it| {
        it.vertices(|vertex| 1.0 + depth_at(it.surface, vertex) / DEEP)
    }),
    SculptGuardKind {
        value: Some(LIMIT),
        ..guard("sculpt.same_side", "Same side", FACING, |it| {
            facing(it, it.surface.face_normal(it.face))
        })
    },
    SculptGuardKind {
        value: Some(GuardValue {
            start: 80.0,
            ..LIMIT
        }),
        ..guard("sculpt.to_user", "Facing the view", FACING, |it| {
            facing(it, it.view)
        })
    },
];

/// Guards that can be on together.
///
/// # Arguments
///
/// * `id` - A stable name.
/// * `order` - The one with the smallest number comes first.
const fn family(id: &'static str, order: i32) -> GuardFamily {
    GuardFamily {
        id,
        order,
        choice: None,
    }
}

/// A guard without a number.
///
/// # Arguments
///
/// * `id` - Its id.
/// * `label` - What the user reads.
/// * `family` - Where it is shown.
/// * `effect` - What it keeps.
const fn guard(
    id: &'static str,
    label: &'static str,
    family: GuardFamily,
    effect: GuardEffect,
) -> SculptGuardKind {
    SculptGuardKind {
        id,
        label,
        family,
        order: 0,
        value: None,
        effect,
    }
}

/// More and more free from a border, up to as many edges as the user wants.
///
/// # Arguments
///
/// * `input` - The surface, and how many edges.
/// * `is_border` - Whether a vertex is on the border.
fn away(input: &GuardInput, is_border: impl Fn(u32) -> bool + Sync) -> Free {
    let most = input.value.round().max(1.0) as u32;
    let steps = input.surface.steps_to(most, is_border);
    let free = steps.into_iter().map(|steps| steps as f32 / most as f32);
    Free::Vertices(free.collect())
}

/// How deep the surface is at a vertex, see [`depth`].
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `vertex` - The vertex.
fn depth_at(surface: &SculptSurface, vertex: u32) -> f32 {
    let around = surface.neighbors(vertex);
    let around = around.map(|other| surface.position(other));
    depth(surface.position(vertex), surface.normal(vertex), around)
}

/// Free where the surface looks almost one way, up to the angle that the user wants. All is free if there is no such way.
///
/// # Arguments
///
/// * `input` - The surface, and the angle.
/// * `way` - The way.
fn facing(input: &GuardInput, way: Vec3) -> Free {
    let limit = input.value;
    let fade = (limit * FADE).max(f32::MIN_POSITIVE);
    input.vertices(|vertex| {
        let normal = input.surface.normal(vertex);
        if way == Vec3::ZERO || normal == Vec3::ZERO {
            return 1.0;
        }
        let angle = normal.angle_between(way).to_degrees();
        ((limit + fade - angle) / fade).clamp(0.0, 1.0)
    })
}
