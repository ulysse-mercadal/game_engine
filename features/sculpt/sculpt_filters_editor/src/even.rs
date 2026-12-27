use editor_api::ui_kit::Icon;
use glam::Vec3;
use sculpt_editor_types::SculptFilterKind;
use sculpt_types::{FilterEffect, FilterInput, FilterWay};

/// How much of what the smoothing takes away comes back from the shape before the filter, and from the place before the
/// pass.
const KEPT_SHAPE: f32 = 0.5;

/// How much of what comes back at a vertex is its own, and not the one of its neighbors.
const OWN_PART: f32 = 0.5;

/// The filters that make the surface softer, or its faces more even.
pub const ALL: [SculptFilterKind; 4] = [
    SculptFilterKind {
        id: "sculpt.filter_smooth",
        label: "Smooth out",
        help: "Softens the whole surface",
        icon: Icon::Smooth,
        order: 0,
        uses_pivot: false,
        way: FilterWay::ByPasses,
        goals: None,
        effect: FilterEffect::Shape(smooth),
    },
    SculptFilterKind {
        id: "sculpt.filter_smooth_surface",
        label: "Smooth the surface",
        help: "Softens the details and keeps the volume",
        icon: Icon::Blur,
        order: 0,
        uses_pivot: false,
        way: FilterWay::ByPasses,
        goals: None,
        effect: FilterEffect::Shape(smooth_surface),
    },
    SculptFilterKind {
        id: "sculpt.filter_relax",
        label: "Relax",
        help: "Evens the faces and keeps the shape",
        icon: Icon::Grid,
        order: 0,
        uses_pivot: false,
        way: FilterWay::ByPasses,
        goals: None,
        effect: FilterEffect::Shape(relax),
    },
    SculptFilterKind {
        id: "sculpt.filter_relax_groups",
        label: "Relax the borders",
        help: "Softens the borders of the groups of faces",
        icon: Icon::Group,
        order: 0,
        uses_pivot: false,
        way: FilterWay::ByPasses,
        goals: None,
        effect: FilterEffect::Shape(relax_groups),
    },
];

/// Brings each vertex to the middle of its neighbors.
///
/// # Arguments
///
/// * `input` - The surface.
fn smooth(input: &FilterInput) -> Vec<Vec3> {
    input.each(|vertex| {
        let place = input.places[vertex as usize];
        place.lerp(input.around(input.places, vertex), input.amount)
    })
}

/// Smooths, then gives back a part of the volume that this took away.
///
/// # Arguments
///
/// * `input` - The surface.
fn smooth_surface(input: &FilterInput) -> Vec<Vec3> {
    let start = input.mesh.positions();
    let smooth = input.each(|vertex| input.around(input.places, vertex));
    let lost = input.each(|vertex| {
        let vertex = vertex as usize;
        smooth[vertex] - start[vertex].lerp(input.places[vertex], KEPT_SHAPE)
    });
    input.each(|vertex| {
        let index = vertex as usize;
        let back = input.around(&lost, vertex).lerp(lost[index], OWN_PART);
        input.places[index].lerp(smooth[index] - back, input.amount)
    })
}

/// Brings each vertex to the middle of its neighbors, along the surface only.
///
/// # Arguments
///
/// * `input` - The surface.
fn relax(input: &FilterInput) -> Vec<Vec3> {
    input.each(|vertex| along(input, vertex, input.around(input.places, vertex)))
}

/// The same for the vertices between groups of faces, with only those that are there too.
///
/// # Arguments
///
/// * `input` - The surface.
fn relax_groups(input: &FilterInput) -> Vec<Vec3> {
    input.each(|vertex| {
        let place = input.places[vertex as usize];
        let goal = input.along_groups(vertex);
        goal.map_or(place, |goal| along(input, vertex, goal))
    })
}

/// Brings a vertex toward a place, along the surface only.
///
/// # Arguments
///
/// * `input` - The surface.
/// * `vertex` - The vertex.
/// * `goal` - The place.
fn along(input: &FilterInput, vertex: u32, goal: Vec3) -> Vec3 {
    let place = input.places[vertex as usize];
    let normal = input.normals[vertex as usize];
    let motion = goal - place;
    place + (motion - normal * motion.dot(normal)) * input.amount
}
