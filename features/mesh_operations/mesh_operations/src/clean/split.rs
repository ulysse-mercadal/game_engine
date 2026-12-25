//! Cuts the faces that are bent or hollow into better ones.

use crate::common::{agreeing, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, newell_normal, triangulate};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::angle_between;
use modeling_types::{Operation, OperationError};

/// How far a corner can go inside of a face that is not hollow: the sine of its angle.
const HOLLOW: f32 = 1e-5;

/// Cuts the selected faces that are not flat.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.split_non_planar")]
pub struct SplitNonPlanar {
    /// How much a face can bend, in radians.
    pub angle: f32,
}

impl Default for SplitNonPlanar {
    fn default() -> Self {
        Self {
            angle: 5_f32.to_radians(),
        }
    }
}

impl Operation for SplitNonPlanar {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        split(mesh, |points| is_flat(points, self.angle.max(0.0)))
    }
}

/// Cuts the selected faces that have a corner that goes inside.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.split_concave")]
pub struct SplitConcave;

impl Operation for SplitConcave {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        split(mesh, is_convex)
    }
}

/// Whether the triangles of a face look almost to the same side.
///
/// # Arguments
///
/// * `points` - The points around the face.
/// * `angle` - The largest angle between two triangles, in radians.
fn is_flat(points: &[Vec3], angle: f32) -> bool {
    let normals = triangulate(points).into_iter();
    let normals = normals.map(|sides| newell_normal(sides.map(|side| points[side]).into_iter()));
    let normals: Vec<_> = normals.collect();
    let farthest = |from: Vec3| {
        let angles = normals
            .iter()
            .map(|normal| (angle_between(from, *normal), *normal));
        angles.max_by(|one, other| one.0.total_cmp(&other.0))
    };
    let first = farthest(newell_normal(points.iter().copied()));
    let across = first.and_then(|(_, normal)| farthest(normal));
    across.is_none_or(|(widest, _)| widest <= angle)
}

/// Whether no corner of a face goes inside, further than what numbers can tell where it is.
///
/// # Arguments
///
/// * `points` - The points around the face.
fn is_convex(points: &[Vec3]) -> bool {
    let normal = newell_normal(points.iter().copied()).normalize_or_zero();
    let farthest = points.iter().map(|point| point.abs().max_element());
    let blur = farthest.fold(0.0, f32::max) * f32::EPSILON * 4.0;
    let count = points.len();
    (0..count).all(|corner| {
        let after = points[(corner + 1) % count] - points[corner];
        let before = points[corner] - points[(corner + count - 1) % count];
        let [a, b] = [before.length(), after.length()];
        before.cross(after).dot(normal) >= -(HOLLOW * a * b + blur * (a + b))
    })
}

/// Cuts the selected faces that are not good into a few parts that are.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `is_good` - Tells whether a face can stay, from the points around it.
///
/// # Errors
///
/// Fails if no face is selected, or if they are all good.
fn split(mesh: &EditMesh, is_good: impl Fn(&[Vec3]) -> bool) -> Result<EditMesh, OperationError> {
    let selection = selected_faces(mesh)?;
    let mut builder = MeshBuilder::new(mesh);
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        builder.copy_vertex(vertex);
    }
    for (edge, ends) in (0..).zip(mesh.edges()) {
        builder.edge(*ends, Mix::copy(edge));
    }
    let mut is_changed = false;
    for (index, face) in (0..).zip(mesh.faces()) {
        let points = face.vertices().map(|vertex| mesh.position(vertex));
        let points: Vec<_> = points.collect();
        if !selection.faces[index as usize] || is_good(&points) {
            builder.copy_face(index, |vertex| vertex);
            continue;
        }
        is_changed = true;
        let corners: Vec<_> = face.vertices().zip(face.indices()).collect();
        for part in parts(&points, &is_good) {
            let corners = part.into_iter().map(|side| corners[side]);
            let corners = corners.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
            builder.face(corners, Mix::copy(index));
        }
    }
    match is_changed {
        true => Ok(agreeing(builder.finish())),
        false => Err(OperationError::new("no selected face has to be cut")),
    }
}

/// Cuts a face in triangles, then removes the cuts that are not needed, the longest ones first.
///
/// # Arguments
///
/// * `points` - The points around the face.
/// * `is_good` - Tells whether a part can stay, from the points around it.
fn parts(points: &[Vec3], is_good: impl Fn(&[Vec3]) -> bool) -> Vec<Vec<usize>> {
    let mut parts: Vec<_> = triangulate(points).into_iter().map(Vec::from).collect();
    let length = |[a, b]: [usize; 2]| points[a].distance_squared(points[b]);
    let mut cuts: Vec<_> = parts.iter().flat_map(|part| sides(part)).collect();
    cuts.retain(|[a, b]| a < b && *b != a + 1 && (*a, *b) != (0, points.len() - 1));
    cuts.sort_by(|one, other| length(*other).total_cmp(&length(*one)));
    for [a, b] in cuts {
        let place = |wanted: [usize; 2]| parts.iter().position(|part| has_side(part, wanted));
        let (Some(one), Some(other)) = (place([a, b]), place([b, a])) else {
            continue;
        };
        let joined = join(&parts[one], &parts[other], [a, b]);
        let around: Vec<_> = joined.iter().map(|side| points[*side]).collect();
        if one != other && is_good(&around) {
            parts[one] = joined;
            parts.swap_remove(other);
        }
    }
    parts
}

/// The sides of a part of a face, each with where it starts and where it ends.
///
/// # Arguments
///
/// * `part` - The points around it, by number.
fn sides(part: &[usize]) -> impl Iterator<Item = [usize; 2]> + '_ {
    let nexts = part.iter().cycle().skip(1);
    part.iter().zip(nexts).map(|(a, b)| [*a, *b])
}

/// Whether a part of a face has a side.
///
/// # Arguments
///
/// * `part` - The points around it, by number.
/// * `wanted` - Where the side starts and where it ends.
fn has_side(part: &[usize], wanted: [usize; 2]) -> bool {
    sides(part).any(|side| side == wanted)
}

/// Two parts of a face without the side between them.
///
/// # Arguments
///
/// * `one` - The points around the first part. It has the side.
/// * `other` - The points around the second part. It has the same side, the other way.
/// * `side` - Where the side starts and where it ends, in the first part.
fn join(one: &[usize], other: &[usize], side: [usize; 2]) -> Vec<usize> {
    let [a, b] = side;
    let from = |part: &[usize], start: usize| {
        let place = part.iter().position(|point| *point == start);
        let mut part = part.to_vec();
        part.rotate_left(place.unwrap_or(0));
        part
    };
    let mut joined = from(one, b);
    let other = from(other, a);
    joined.extend(&other[1..other.len() - 1]);
    joined
}
