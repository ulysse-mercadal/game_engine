mod dome;
mod maker;
mod plan;

use edit_mesh_types::{Domain, EditMesh, LARGEST};
use glam::Vec3;
use maker::Maker;
use plan::Plan;

/// How to cut edges or corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bevel {
    pub target: BevelTarget,
    /// From the old edge to the new ones, along the faces.
    pub width: f32,
    /// How many faces replace each edge.
    pub segments: u32,
    /// The curve from one side to the other: 0.5 is round, 0.25 flat, and close to 1 keeps the
    /// old edge.
    pub profile: f32,
    /// Makes the width smaller where faces would go over each other.
    pub is_clamped: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BevelTarget {
    Vertices,
    #[default]
    Edges,
}

/// A mesh once it is cut.
#[derive(Clone, Debug)]
pub struct Beveled {
    pub mesh: EditMesh,
    /// The faces that were there come first. This is the first one of the others.
    pub first_new_face: u32,
}

/// Replaces edges, or vertices, by new faces. Edges stay if they do not have two faces,
/// or if these do not turn the same way. `None` if there would be more than about
/// [`LARGEST`] faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `bevel` - The settings.
/// * `weight` - Gives for each edge, or each vertex, the part of the width that it gets. Nothing happens to those with 0.
pub fn bevel(mesh: &EditMesh, bevel: &Bevel, weight: impl Fn(u32) -> f32) -> Option<Beveled> {
    let mut plan = Plan::new(mesh, *bevel, weight);
    if bevel.is_clamped {
        plan.clamp();
    }
    if plan.size() > LARGEST {
        return None;
    }
    Some(match plan.scale > 0.0 && plan.is_cut.contains(&true) {
        true => Maker::new(&plan).make(),
        false => Beveled {
            mesh: mesh.clone(),
            first_new_face: mesh.count(Domain::Face) as u32,
        },
    })
}

/// A point between `a` and `b`, on a curve that goes towards `corner`. With a profile of 0.5
/// and a right angle, it is a circle.
///
/// # Arguments
///
/// * `a` - Where the curve starts.
/// * `b` - Where it ends.
/// * `corner` - Where it goes towards.
/// * `part` - How far along the curve the point is, from 0 to 1.
/// * `profile` - The shape of the curve, from 0 to 1.
fn curve(a: Vec3, b: Vec3, corner: Vec3, part: f32, profile: f32) -> Vec3 {
    let center = a + b - corner;
    let (sine, cosine) = (part * std::f32::consts::FRAC_PI_2).sin_cos();
    center + (a - center) * bend(cosine, profile) + (b - center) * bend(sine, profile)
}

/// Changes the sine or the cosine of a circle for another profile.
///
/// # Arguments
///
/// * `value` - The sine or the cosine, from 0 to 1.
/// * `profile` - The shape of the curve, from 0 to 1.
fn bend(value: f32, profile: f32) -> f32 {
    let power = -std::f32::consts::LN_2 / profile.clamp(0.05, 0.99).sqrt().ln();
    value.max(0.0).powf(2.0 / power)
}
