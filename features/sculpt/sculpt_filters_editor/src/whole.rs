use editor_api::ui_kit::Icon;
use glam::Vec3;
use mesh_tools_types::random_part;
use sculpt_editor_types::SculptFilterKind;
use sculpt_types::{FilterEffect, FilterInput, FilterWay};

/// How far an amount of 1 moves the surface, as a part of the size of the mesh.
const REACH: f32 = 0.25;

/// The filters that change the whole shape.
pub const ALL: [SculptFilterKind; 4] = [
    SculptFilterKind {
        id: "sculpt.filter_inflate",
        label: "Inflate",
        help: "Moves the surface outward",
        icon: Icon::Inflate,
        order: 0,
        uses_pivot: false,
        way: FilterWay::AtOnce,
        goals: None,
        effect: FilterEffect::Shape(|input| along_normals(input, |_| 1.0)),
    },
    SculptFilterKind {
        id: "sculpt.filter_scale",
        label: "Resize",
        help: "Moves the surface away from the pivot",
        icon: Icon::Scale,
        order: 0,
        uses_pivot: true,
        way: FilterWay::AtOnce,
        goals: None,
        effect: FilterEffect::Shape(|input| {
            input.each(|vertex| {
                let place = input.places[vertex as usize];
                place + (place - input.center) * input.amount
            })
        }),
    },
    SculptFilterKind {
        id: "sculpt.filter_sphere",
        label: "Toward a sphere",
        help: "Brings the surface to a sphere around the pivot",
        icon: Icon::ToSphere,
        order: 0,
        uses_pivot: true,
        way: FilterWay::AtOnce,
        goals: None,
        effect: FilterEffect::Shape(toward_sphere),
    },
    SculptFilterKind {
        id: "sculpt.filter_random",
        label: "At random",
        help: "Moves each vertex in or out by chance",
        icon: Icon::Randomize,
        order: 0,
        uses_pivot: false,
        way: FilterWay::AtOnce,
        goals: None,
        effect: FilterEffect::Shape(|input| {
            along_normals(input, |vertex| random_part(vertex, input.seed) - 0.5)
        }),
    },
];

/// Moves each vertex along the normal of the surface.
///
/// # Arguments
///
/// * `input` - The surface.
/// * `share` - How far each vertex goes, as a part of the others.
fn along_normals(input: &FilterInput, share: impl Fn(u32) -> f32 + Sync) -> Vec<Vec3> {
    let length = input.amount * input.size * REACH;
    input.each(|vertex| {
        let index = vertex as usize;
        input.places[index] + input.normals[index] * (length * share(vertex))
    })
}

/// Brings each vertex to a sphere that is as large as the mesh is on average.
///
/// # Arguments
///
/// * `input` - The surface.
fn toward_sphere(input: &FilterInput) -> Vec<Vec3> {
    let distances = input
        .places
        .iter()
        .map(|it| f64::from(it.distance(input.center)));
    let radius = (distances.sum::<f64>() / input.places.len().max(1) as f64) as f32;
    let share = input.amount.clamp(-1.0, 1.0);
    input.each(|vertex| {
        let place = input.places[vertex as usize];
        let way = (place - input.center).normalize_or_zero();
        place.lerp(input.center + way * radius, share)
    })
}
