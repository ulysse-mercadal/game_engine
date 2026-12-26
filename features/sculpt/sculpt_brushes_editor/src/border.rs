use crate::walk::{middle_of, walk};
use glam::{Quat, Vec3};
use sculpt_editor_types::{OwnSetting, OwnUnit};
use sculpt_types::{Dab, GripInput, Gripped, Hinge, SculptSample, SculptSurface};
use std::collections::{HashMap, HashSet};

/// How many times the directions along the border get closer to those beside them.
const SMOOTHING: usize = 4;

/// Below this length, directions that are added go everywhere, as a part of how many they are.
const SAME_WAY: f32 = 0.5;

/// What the brush does with a border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Bend,
    Twist,
    Enlarge,
    Inflate,
    Move,
}

impl Change {
    /// All of them, in the order that the user sees.
    const ALL: [Self; 5] = [
        Self::Bend,
        Self::Twist,
        Self::Enlarge,
        Self::Inflate,
        Self::Move,
    ];

    /// The one that the user chose.
    ///
    /// # Arguments
    ///
    /// * `own` - What only this brush has.
    fn of(own: [f32; 2]) -> Self {
        let chosen = Self::ALL.get(own[0] as usize);
        chosen.copied().unwrap_or(Self::Bend)
    }
}

/// What the user chooses.
pub const OWN: [OwnSetting; 1] = [OwnSetting {
    label: "Effect",
    start: 0.0,
    limits: [0.0, 4.0],
    unit: OwnUnit::Choice(&[
        "Bend border",
        "Twist border",
        "Enlarge border",
        "Inflate border",
        "Move border",
    ]),
}];

/// Holds the whole border that is the closest to the brush, and what is beside it up to the radius of the brush.
///
/// # Arguments
///
/// * `input` - Where the brush is.
pub fn grip(input: &GripInput) -> Vec<Gripped> {
    held(input, Change::of(input.own))
}

/// The same, for what the brush does with it.
///
/// # Arguments
///
/// * `input` - Where the brush is.
/// * `change` - What it does.
pub fn held(input: &GripInput, change: Change) -> Vec<Gripped> {
    let GripInput {
        surface,
        center,
        radius,
        ..
    } = *input;
    let Some(first) = nearest_on_border(surface, center, radius) else {
        return Vec::new();
    };
    let border = border_from(surface, first);
    let inward = inward(surface, &border);
    let whole = whole(surface, &border, &inward);
    let hinge = |vertex: &u32| {
        let hinge = match change {
            Change::Twist => whole,
            Change::Enlarge => Hinge {
                axis: -inward[&first],
                ..local(surface, *vertex, inward[vertex], radius)
            },
            _ => local(surface, *vertex, inward[vertex], radius),
        };
        (*vertex, hinge)
    };
    let hinges = border.iter().map(hinge).collect();
    let mut reached: Vec<_> = walk(surface, &border, radius).into_iter().collect();
    reached.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let hinges = spread(surface, &reached, hinges);
    let gripped = reached.into_iter().map(|(vertex, way)| Gripped {
        vertex,
        distance: way / radius,
        hinge: hinges[&vertex],
    });
    gripped.collect()
}

/// What a vertex of a border turns around: where the surface that the brush reaches ends.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `vertex` - The vertex.
/// * `inward` - Where the surface goes on from it.
/// * `radius` - The size of the brush.
fn local(surface: &SculptSurface, vertex: u32, inward: Vec3, radius: f32) -> Hinge {
    Hinge {
        center: surface.position(vertex) + inward * radius,
        axis: surface.normal(vertex).cross(inward).normalize_or_zero(),
        ahead: -inward,
    }
}

/// Gives a hinge to each vertex beside a border: between those of its neighbors that are closer to the border.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `reached` - The vertices, with how far they are from the border, the closest one first.
/// * `hinges` - Those of the border.
fn spread(
    surface: &SculptSurface,
    reached: &[(u32, f32)],
    mut hinges: HashMap<u32, Hinge>,
) -> HashMap<u32, Hinge> {
    let ways: HashMap<_, _> = reached.iter().copied().collect();
    for (vertex, way) in reached {
        if hinges.contains_key(vertex) {
            continue;
        }
        let place = surface.position(*vertex);
        let mut sum = Hinge::default();
        let mut total = 0.0;
        for next in surface.visible_neighbors(*vertex) {
            let Some(hinge) = hinges.get(&next).filter(|_| ways[&next] < *way) else {
                continue;
            };
            let weight = 1.0
                / surface
                    .position(next)
                    .distance(place)
                    .max(f32::MIN_POSITIVE);
            sum.center += hinge.center * weight;
            sum.axis += hinge.axis * weight;
            sum.ahead += hinge.ahead * weight;
            total += weight;
        }
        let hinge = Hinge {
            center: if total > 0.0 {
                sum.center / total
            } else {
                place
            },
            axis: sum.axis.normalize_or_zero(),
            ahead: sum.ahead.normalize_or_zero(),
        };
        hinges.insert(*vertex, hinge);
    }
    hinges
}

/// Changes the border as the user chose.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
pub fn change(sample: &SculptSample, dab: &Dab) -> Vec3 {
    changed(sample, dab, Change::of(dab.own))
}

/// Does something with the border.
///
/// # Arguments
///
/// * `sample` - The vertex.
/// * `dab` - Where the brush is.
/// * `change` - What to do.
pub fn changed(sample: &SculptSample, dab: &Dab, change: Change) -> Vec3 {
    let Hinge {
        center,
        axis,
        ahead,
    } = sample.hinge;
    let drag = dab.place.drag * dab.strength;
    let turned = |angle: f32| {
        let offset = sample.now.position - center;
        let turn = Quat::from_axis_angle(axis, angle * sample.weight);
        (turn * offset - offset) / sample.weight
    };
    match change {
        Change::Bend | Change::Twist if axis == Vec3::ZERO => Vec3::ZERO,
        Change::Bend => turned(drag.dot(dab.normal) / dab.place.radius),
        Change::Twist => turned(dab.turn_around(axis) * dab.strength),
        Change::Enlarge => ahead * drag.dot(axis),
        Change::Inflate => sample.now.normal * drag.dot(dab.normal),
        Change::Move => drag,
    }
}

/// The vertex on a border that is the closest to the brush. `None` if there is none below it.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `center` - Where the brush is.
/// * `radius` - Its size.
fn nearest_on_border(surface: &SculptSurface, center: Vec3, radius: f32) -> Option<u32> {
    let vertices = surface.within(center, radius).into_iter();
    let distance = |vertex: &u32| surface.position(*vertex).distance_squared(center);
    vertices
        .filter(|vertex| surface.along_border(*vertex).next().is_some())
        .min_by(|a, b| distance(a).total_cmp(&distance(b)).then(a.cmp(b)))
}

/// All the vertices of a border.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `first` - One of them.
fn border_from(surface: &SculptSurface, first: u32) -> Vec<u32> {
    let mut known = HashSet::from([first]);
    let mut left = vec![first];
    let mut border = Vec::new();
    while let Some(vertex) = left.pop() {
        border.push(vertex);
        left.extend(
            surface
                .along_border(vertex)
                .filter(|next| known.insert(*next)),
        );
    }
    border
}

/// Where the surface goes on from each vertex of a border, with a length of 1.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `border` - The vertices of the border.
fn inward(surface: &SculptSurface, border: &[u32]) -> HashMap<u32, Vec3> {
    let first = |vertex: &u32| {
        let place = surface.position(*vertex);
        let offsets = surface.visible_neighbors(*vertex);
        let inside: Vec3 = offsets.map(|next| surface.position(next) - place).sum();
        let sides = surface.along_border(*vertex);
        let sides: Vec<_> = sides.map(|next| surface.position(next)).collect();
        let way = match sides[..] {
            [one, other] => surface.normal(*vertex).cross(other - one),
            _ => inside,
        };
        (*vertex, way * way.dot(inside).signum())
    };
    let mut ways: HashMap<_, _> = border.iter().map(first).collect();
    for _ in 0..SMOOTHING {
        let smooth = |vertex: &u32| {
            let beside = surface.along_border(*vertex);
            let sum = beside.map(|it| ways[&it].normalize_or_zero()).sum::<Vec3>();
            (*vertex, sum + ways[vertex].normalize_or_zero())
        };
        ways = border.iter().map(smooth).collect();
    }
    let ways = ways.into_iter();
    ways.map(|(vertex, way)| (vertex, way.normalize_or_zero()))
        .collect()
}

/// What a whole border turns around: its middle, and the way that it opens to. That is where the surface looks if the border
/// is around something flat.
///
/// # Arguments
///
/// * `surface` - The surface.
/// * `border` - The vertices of the border.
/// * `inward` - Where the surface goes on from each of them.
fn whole(surface: &SculptSurface, border: &[u32], inward: &HashMap<u32, Vec3>) -> Hinge {
    let count = border.len() as f32;
    let center = middle_of(surface, border, |vertex| surface.along_border(vertex));
    let normals = border.iter().map(|vertex| surface.normal(*vertex));
    let open = -border.iter().map(|vertex| inward[vertex]).sum::<Vec3>() / count;
    let way = match open.length() > SAME_WAY {
        true => open,
        false => normals.sum(),
    };
    let axis = way.normalize_or_zero();
    Hinge {
        center: center.unwrap_or_default(),
        axis,
        ahead: axis,
    }
}
