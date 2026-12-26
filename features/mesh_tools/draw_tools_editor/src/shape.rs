use editor_api::ui_kit::Icon;
use glam::Vec3;
use std::f32::consts::TAU;

/// A shape that can be drawn. Without settings, it fills a box of one meter around its center.
pub struct Shape {
    /// The id of the tool.
    pub id: &'static str,
    /// What the user reads for the tool, in English.
    pub label: &'static str,
    pub icon: Icon,
    /// Where the tool is among the others.
    pub order: i32,
    /// The id of the operation that adds it.
    pub kind: &'static str,
    outline: Outline,
}

/// What is drawn of a shape before it is there.
enum Outline {
    Box,
    Cylinder,
    Cone,
    Ball,
}

pub const SHAPES: [Shape; 6] = [
    Shape {
        id: "draw_tools.cube",
        label: "Draw a cube",
        icon: Icon::Cube,
        order: 200,
        kind: "mesh.add_cube",
        outline: Outline::Box,
    },
    Shape {
        id: "draw_tools.cone",
        label: "Draw a cone",
        icon: Icon::Cone,
        order: 210,
        kind: "mesh.add_cone",
        outline: Outline::Cone,
    },
    Shape {
        id: "draw_tools.cylinder",
        label: "Draw a cylinder",
        icon: Icon::Cylinder,
        order: 220,
        kind: "mesh.add_cylinder",
        outline: Outline::Cylinder,
    },
    Shape {
        id: "draw_tools.sphere",
        label: "Draw a sphere",
        icon: Icon::Sphere,
        order: 230,
        kind: "mesh.add_sphere",
        outline: Outline::Ball,
    },
    Shape {
        id: "draw_tools.round_cube",
        label: "Draw a round cube",
        icon: Icon::RoundCube,
        order: 240,
        kind: "mesh.add_round_cube",
        outline: Outline::Ball,
    },
    Shape {
        id: "draw_tools.icosphere",
        label: "Draw an icosphere",
        icon: Icon::Icosphere,
        order: 250,
        kind: "mesh.add_icosphere",
        outline: Outline::Ball,
    },
];

impl Shape {
    /// Lines that show the shape, each from point to point, in its box of one meter.
    pub fn outline(&self) -> Vec<Vec<Vec3>> {
        let (low, high) = (Vec3::NEG_Y / 2.0, Vec3::Y / 2.0);
        let around = circle(Vec3::X, Vec3::Z);
        let raised = |line: &[Vec3], by: Vec3| line.iter().map(|point| *point + by).collect();
        let sides = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z].map(|side| side / 2.0);
        match self.outline {
            Outline::Box => {
                let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
                let corners = corners.map(|(x, z)| Vec3::new(x, 0.0, z));
                let square = [corners.as_slice(), &corners[..1]].concat();
                let walls = corners.map(|corner| vec![corner + low, corner + high]);
                let ends = [raised(&square, low), raised(&square, high)];
                ends.into_iter().chain(walls).collect()
            }
            Outline::Cylinder => {
                let walls = sides.map(|side| vec![side + low, side + high]);
                let ends = [raised(&around, low), raised(&around, high)];
                ends.into_iter().chain(walls).collect()
            }
            Outline::Cone => {
                let walls = sides.map(|side| vec![side + low, high]);
                walls.into_iter().chain([raised(&around, low)]).collect()
            }
            Outline::Ball => {
                let upright = [circle(Vec3::X, Vec3::Y), circle(Vec3::Z, Vec3::Y)];
                upright.into_iter().chain([around]).collect()
            }
        }
    }
}

/// A circle of one meter, that goes back to its first point.
///
/// # Arguments
///
/// * `right` - The direction of its first point.
/// * `up` - The direction that it goes to from there.
fn circle(right: Vec3, up: Vec3) -> Vec<Vec3> {
    const STEPS: u32 = 48;
    let point = |step: u32| {
        let (sine, cosine) = (step as f32 / STEPS as f32 * TAU).sin_cos();
        (right * cosine + up * sine) / 2.0
    };
    (0..=STEPS).map(point).collect()
}
