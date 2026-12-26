use glam::{DVec3, Vec3};
use sculpt_editor_types::SculptPivotKind;
use sculpt_types::PivotInput;

/// The mask of the border between what is protected and what is not.
const HALF: f32 = 0.5;

/// What a sculpture can be turned and resized around.
pub const ALL: [SculptPivotKind; 3] = [
    SculptPivotKind {
        id: "sculpt.pivot_free",
        label: "Middle of what is free",
        order: 0,
        place: middle_of_free,
    },
    SculptPivotKind {
        id: "sculpt.pivot_border",
        label: "Border of the mask",
        order: 1,
        place: border_of_mask,
    },
    SculptPivotKind {
        id: "sculpt.pivot_origin",
        label: "Origin of the object",
        order: 2,
        place: |_| Some(Vec3::ZERO),
    },
];

/// The middle of what can move. What is partly protected counts less.
///
/// # Arguments
///
/// * `input` - The sculpture.
fn middle_of_free(input: &PivotInput) -> Option<Vec3> {
    let places = input.sculpture.mesh.positions().iter().copied();
    let places = places.zip(input.free.iter().copied());
    middle(places.filter(|(place, _)| input.counts(*place)))
}

/// The middle of the line where the mask goes past a half. What is put away does not count.
///
/// # Arguments
///
/// * `input` - The sculpture.
fn border_of_mask(input: &PivotInput) -> Option<Vec3> {
    let sculpture = input.sculpture;
    let edges = (0..).zip(sculpture.mesh.edges());
    let seen = edges.filter(|(edge, _)| {
        let mut faces = sculpture.topology.edge_faces(*edge);
        faces.any(|face| !sculpture.hidden[face as usize])
    });
    let crossings = seen.filter_map(|(_, ends)| {
        let [a, b] = ends.map(|vertex| sculpture.mask[vertex as usize]);
        let share = (HALF - a) / (b - a);
        let [from, to] = ends.map(|vertex| sculpture.mesh.position(vertex));
        ((a > HALF) != (b > HALF)).then(|| (from.lerp(to, share), 1.0))
    });
    middle(crossings.filter(|(place, _)| input.counts(*place)))
}

/// The mean of some places. `None` if none of them counts.
///
/// # Arguments
///
/// * `places` - The places, with how much each one counts.
fn middle(places: impl Iterator<Item = (Vec3, f32)>) -> Option<Vec3> {
    let (sum, count) = places.fold((DVec3::ZERO, 0.0), |(sum, count), (place, share)| {
        let share = f64::from(share);
        (sum + place.as_dvec3() * share, count + share)
    });
    (count > 0.0).then(|| (sum / count).as_vec3())
}
