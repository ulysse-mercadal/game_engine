//! How much each vertex of a mesh follows each one of a cage.

use edit_mesh_types::{Domain, EditMesh};
use glam::{DVec3, Vec3};
use mesh_tools_types::in_parallel;
use std::f64::consts::PI;

/// What the weakest links of a vertex can add up to for them to be left out.
const LEAST: f64 = 2e-3;
/// What is closer than this is at the same place.
const CLOSE: f64 = 1e-7;

/// The links of a mesh with a cage, as both were.
#[derive(Debug)]
pub struct Links {
    mesh: Vec<Vec3>,
    cage: EditMesh,
    /// For each vertex, those of the cage that it follows, and how much.
    vertices: Vec<Vec<(u32, f32)>>,
}

impl Links {
    /// Finds them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The vertices that follow the cage.
    /// * `cage` - The cage, in the same space.
    pub fn new(mesh: &[Vec3], cage: EditMesh) -> Self {
        let points: Vec<_> = cage.positions().iter().map(|it| it.as_dvec3()).collect();
        let faces = 0..cage.count(Domain::Face) as u32;
        let triangles = faces.flat_map(|face| {
            let vertices: Vec<_> = cage.face(face).vertices().collect();
            let triangles = cage.face_triangles(face).into_iter();
            let triangles = triangles.map(|it| it.map(|corner| vertices[corner]));
            triangles.collect::<Vec<_>>()
        });
        let triangles: Vec<_> = triangles.collect();
        let links = |vertex: usize| links(mesh[vertex].as_dvec3(), &points, &triangles);
        Self {
            mesh: mesh.to_vec(),
            vertices: in_parallel(mesh.len(), links),
            cage,
        }
    }

    /// Whether these are the links of a mesh and a cage.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The vertices of the mesh.
    /// * `rest` - Those of the cage.
    /// * `cage` - What has its faces.
    pub fn is_for(&self, mesh: &[Vec3], rest: &[Vec3], cage: &EditMesh) -> bool {
        self.mesh == mesh && self.cage.positions() == rest && self.cage.has_same_faces(cage)
    }

    /// What a vertex gets from the cage.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex of the mesh.
    /// * `values` - Those of the vertices of the cage.
    pub fn mix(&self, vertex: usize, values: &[Vec3]) -> Vec3 {
        let links = self.vertices[vertex].iter();
        links
            .map(|(other, share)| values[*other as usize] * *share)
            .sum()
    }
}

/// How much a place follows each vertex of a cage. The place is where these vertices are once mixed that
/// way. This is the method of Ju, Schaefer and Warren in "Mean value coordinates for closed triangular
/// meshes".
///
/// # Arguments
///
/// * `place` - The place.
/// * `points` - The vertices of the cage.
/// * `triangles` - Its faces, cut in triangles.
fn links(place: DVec3, points: &[DVec3], triangles: &[[u32; 3]]) -> Vec<(u32, f32)> {
    let ways: Vec<_> = points.iter().map(|point| *point - place).collect();
    let distances: Vec<_> = ways.iter().map(|way| way.length()).collect();
    let size = distances.iter().copied().fold(0.0, f64::max);
    if let Some(vertex) = distances.iter().position(|it| *it <= size * CLOSE) {
        return vec![(vertex as u32, 1.0)];
    }
    let mut weights = vec![0.0; points.len()];
    for corners in triangles {
        let corners = corners.map(|corner| corner as usize);
        let ways = corners.map(|corner| ways[corner] / distances[corner]);
        let far = corners.map(|corner| distances[corner]);
        match seen(ways, far) {
            Seen::Nothing => {}
            Seen::Part(parts) => add(&mut weights, corners, parts),
            Seen::Everything(parts) => {
                weights.fill(0.0);
                add(&mut weights, corners, parts);
                break;
            }
        }
    }
    strongest(weights)
}

/// Leaves out the weights that change nothing, and makes the sum of the others 1.
///
/// # Arguments
///
/// * `weights` - The one of each vertex of the cage.
fn strongest(weights: Vec<f64>) -> Vec<(u32, f32)> {
    let mut lost = weights.iter().map(|weight| weight.abs()).sum::<f64>() * LEAST;
    let mut links: Vec<_> = (0..).zip(weights).collect();
    links.sort_by(|(_, one), (_, other)| one.abs().total_cmp(&other.abs()));
    let weak = links.iter().take_while(|(_, weight)| {
        lost -= weight.abs();
        lost >= 0.0
    });
    let kept = links.split_off(weak.count());
    let total: f64 = kept.iter().map(|(_, weight)| weight).sum();
    let links = kept
        .into_iter()
        .map(|(vertex, weight)| (vertex, (weight / total) as f32));
    links.collect()
}

/// Adds what a triangle gives to its three corners.
///
/// # Arguments
///
/// * `weights` - Those of all the vertices.
/// * `corners` - The vertices of the triangle.
/// * `parts` - What each one gets.
fn add(weights: &mut [f64], corners: [usize; 3], parts: [f64; 3]) {
    for (corner, part) in corners.into_iter().zip(parts) {
        weights[corner] += part;
    }
}

/// What a triangle gives to its corners, seen from a place.
enum Seen {
    /// It is seen from its side.
    Nothing,
    Part([f64; 3]),
    /// The place is on it: no other triangle counts.
    Everything([f64; 3]),
}

/// Looks at a triangle from a place.
///
/// # Arguments
///
/// * `ways` - The direction of each corner, of length 1.
/// * `far` - How far each corner is.
fn seen(ways: [DVec3; 3], far: [f64; 3]) -> Seen {
    let next = |index: usize| (index + 1) % 3;
    let last = |index: usize| (index + 2) % 3;
    let angles = [0, 1, 2].map(|index| {
        let across = ways[next(index)].distance(ways[last(index)]);
        2.0 * (across / 2.0).min(1.0).asin()
    });
    let half = angles.iter().sum::<f64>() / 2.0;
    if PI - half < CLOSE {
        let part = |index: usize| angles[index].sin() * far[next(index)] * far[last(index)];
        return Seen::Everything([0, 1, 2].map(part));
    }
    let cosines = [0, 1, 2].map(|index| {
        let sides = angles[next(index)].sin() * angles[last(index)].sin();
        2.0 * half.sin() * (half - angles[index]).sin() / sides - 1.0
    });
    let side = ways[0].dot(ways[1].cross(ways[2])).signum();
    let sines = cosines.map(|cosine| side * (1.0 - cosine * cosine).max(0.0).sqrt());
    if !sines.iter().all(|sine| sine.abs() > CLOSE) {
        return Seen::Nothing;
    }
    Seen::Part([0, 1, 2].map(|index| {
        let (next, last) = (next(index), last(index));
        let angle = angles[index] - cosines[next] * angles[last] - cosines[last] * angles[next];
        angle / (far[index] * angles[next].sin() * sines[last])
    }))
}
