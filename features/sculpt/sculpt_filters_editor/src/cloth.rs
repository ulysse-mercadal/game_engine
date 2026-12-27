use editor_api::ui_kit::Icon;
use glam::Vec3;
use sculpt_editor_types::SculptFilterKind;
use sculpt_types::{ClothFilter, FilterEffect, FilterWay};

/// How fast an amount of 1 makes the cloth go each time, as a part of the size of the mesh.
const SPEED: f32 = 0.02;

const BASE: SculptFilterKind = SculptFilterKind {
    id: "",
    label: "",
    help: "",
    icon: Icon::Grid,
    order: 0,
    uses_pivot: false,
    way: FilterWay::ByPassesBothWays,
    goals: None,
    effect: FilterEffect::Cloth(ClothFilter::Grow),
};

/// The filters that move the mesh as cloth.
pub const ALL: [SculptFilterKind; 5] = [
    SculptFilterKind {
        id: "sculpt.cloth_gravity",
        label: "Gravity",
        help: "Lets the cloth fall, held by what is protected",
        effect: FilterEffect::Cloth(ClothFilter::Push(|input, _| {
            input.down * (input.size * input.amount * SPEED)
        })),
        ..BASE
    },
    SculptFilterKind {
        id: "sculpt.cloth_inflate",
        label: "Inflate",
        help: "Fills the cloth with air",
        icon: Icon::Inflate,
        effect: FilterEffect::Cloth(ClothFilter::Push(|input, vertex| {
            input.normals[vertex as usize] * (input.size * input.amount * SPEED)
        })),
        ..BASE
    },
    SculptFilterKind {
        id: "sculpt.cloth_grow",
        label: "Enlarge",
        help: "Adds cloth, which folds",
        icon: Icon::Spread,
        ..BASE
    },
    SculptFilterKind {
        id: "sculpt.cloth_pinch",
        label: "Tighten",
        help: "Pulls the cloth to the pivot",
        icon: Icon::Pinch,
        uses_pivot: true,
        effect: FilterEffect::Cloth(ClothFilter::Push(|input, vertex| {
            let offset: Vec3 = input.center - input.places[vertex as usize];
            let near = offset / (input.size * NEAR).max(f32::MIN_POSITIVE);
            near.clamp_length_max(1.0) * (input.size * input.amount * SPEED)
        })),
        ..BASE
    },
    SculptFilterKind {
        id: "sculpt.cloth_scale",
        label: "Resize",
        help: "Moves the cloth away from the pivot",
        icon: Icon::Scale,
        uses_pivot: true,
        effect: FilterEffect::Cloth(ClothFilter::Push(|input, vertex| {
            (input.places[vertex as usize] - input.center) * (input.amount * SPEED)
        })),
        ..BASE
    },
];

/// Below this distance from the pivot, the cloth is pulled less and less, as a part of the size of the mesh.
const NEAR: f32 = 0.1;
