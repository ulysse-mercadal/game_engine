use editor_api::ui_kit::Icon;
use glam::Vec3;
use sculpt_editor_types::SculptFilterKind;
use sculpt_types::{FilterEffect, FilterInput, FilterWay};

/// How many times the surface is smoothed to find what sticks out of it.
const SMOOTH_PASSES: usize = 8;

/// How much an amount of 1 makes what sticks out larger.
const STRONGER: f32 = 2.0;

/// The filters that make the relief stronger, or the opposite.
pub const ALL: [SculptFilterKind; 3] = [
    SculptFilterKind {
        id: "sculpt.filter_sharpen",
        label: "Accentuate",
        help: "Makes ridges and hollows stronger",
        icon: Icon::Sharpen,
        order: 0,
        uses_pivot: false,
        way: FilterWay::AtOnce,
        goals: None,
        effect: FilterEffect::Shape(|input| away_from_smooth(input, SMOOTH_PASSES)),
    },
    SculptFilterKind {
        id: "sculpt.filter_details",
        label: "Bring out details",
        help: "Makes only the smallest relief stronger",
        icon: Icon::Bump,
        order: 0,
        uses_pivot: false,
        way: FilterWay::AtOnce,
        goals: None,
        effect: FilterEffect::Shape(|input| away_from_smooth(input, 1)),
    },
    SculptFilterKind {
        id: "sculpt.filter_erase_relief",
        label: "Erase the relief",
        help: "Removes the details of the levels",
        icon: Icon::EraseRelief,
        order: 0,
        uses_pivot: false,
        way: FilterWay::AtOnce,
        goals: Some(|sculpture| {
            let flat = sculpture.without_details();
            flat.ok_or("The mesh needs several levels of detail")
        }),
        effect: FilterEffect::Shape(to_goals),
    },
];

/// Moves each vertex away from where it would be on a smoother surface. Below 0, it goes there at most.
///
/// # Arguments
///
/// * `input` - The surface.
/// * `passes` - How many times to smooth it. The more there are, the larger the relief that counts.
fn away_from_smooth(input: &FilterInput, passes: usize) -> Vec<Vec3> {
    let smooth = input.smoothed(passes);
    let stronger = (input.amount * STRONGER).max(-1.0);
    input.each(|vertex| {
        let index = vertex as usize;
        let place = input.places[index];
        let normal = input.normals[index];
        let height = normal * (place - smooth[index]).dot(normal);
        place + height * stronger
    })
}

/// Brings each vertex to where it should be, or away from there below 0.
///
/// # Arguments
///
/// * `input` - The surface.
fn to_goals(input: &FilterInput) -> Vec<Vec3> {
    let amount = input.amount.min(1.0);
    input.each(|vertex| {
        let place = input.places[vertex as usize];
        let goal = input.goals.get(vertex as usize);
        goal.map_or(place, |goal| place.lerp(*goal, amount))
    })
}
