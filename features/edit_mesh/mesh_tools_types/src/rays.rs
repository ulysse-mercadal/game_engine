use edit_mesh_types::{Domain, EditMesh, names, triangulate};
use glam::Vec3;
use std::ops::Range;

/// Triangles in a box that is not cut again.
const SMALLEST: usize = 4;

/// Finds fast where rays meet a mesh. It is only right until the mesh changes, and leaves out
/// the faces that are hidden.
#[derive(Clone, Debug, Default)]
pub struct MeshRays {
    /// Boxes in boxes. The first half of what a box holds comes right after it.
    boxes: Vec<Bounds>,
    triangles: Vec<Triangle>,
}

#[derive(Clone, Debug)]
struct Bounds {
    low: Vec3,
    high: Vec3,
    inside: Inside,
}

#[derive(Clone, Debug)]
enum Inside {
    Triangles(Range<usize>),
    /// Where the box of the second half is.
    Halves(usize),
}

#[derive(Clone, Copy, Debug)]
struct Triangle {
    corners: [Vec3; 3],
    face: u32,
}

/// Where a ray meets a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    pub face: u32,
    /// For a direction of length 1.
    pub distance: f32,
}

#[derive(Clone, Copy)]
struct Ray {
    origin: Vec3,
    direction: Vec3,
}

impl MeshRays {
    pub fn new(mesh: &EditMesh) -> Self {
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        let is_hidden = |face: u32| hidden.is_some_and(|hidden| hidden[face as usize]);
        let faces = (0..mesh.count(Domain::Face) as u32).filter(|face| !is_hidden(*face));
        let triangles = faces.flat_map(|face| {
            let vertices = mesh.face(face);
            let points: Vec<_> = vertices.vertices().map(|it| mesh.position(it)).collect();
            let triangles = triangulate(&points).into_iter();
            let triangles = triangles.map(|corners| Triangle {
                corners: corners.map(|corner| points[corner]),
                face,
            });
            triangles.collect::<Vec<_>>()
        });
        let mut rays = Self {
            triangles: triangles.collect(),
            boxes: Vec::new(),
        };
        if !rays.triangles.is_empty() {
            rays.add_box(0..rays.triangles.len());
        }
        rays
    }

    fn add_box(&mut self, range: Range<usize>) {
        let triangles = &mut self.triangles[range.clone()];
        let corners = triangles.iter().flat_map(|it| it.corners);
        let (low, high) = around(corners);
        let index = self.boxes.len();
        self.boxes.push(Bounds {
            low,
            high,
            inside: Inside::Triangles(range.clone()),
        });
        if range.len() <= SMALLEST {
            return;
        }
        let (low, high) = around(triangles.iter().map(Triangle::center));
        let axis = (high - low).max_position();
        let half = triangles.len() / 2;
        triangles
            .select_nth_unstable_by(half, |a, b| a.center()[axis].total_cmp(&b.center()[axis]));
        let middle = range.start + half;
        self.add_box(range.start..middle);
        self.boxes[index].inside = Inside::Halves(self.boxes.len());
        self.add_box(middle..range.end);
    }

    /// The first face that a ray meets, on either side. `distances` are those to look at.
    pub fn hit(&self, origin: Vec3, direction: Vec3, distances: Range<f32>) -> Option<RayHit> {
        let ray = Ray { origin, direction };
        let mut nearest = None;
        let mut end = distances.end;
        let mut waiting = match self.boxes.is_empty() {
            true => Vec::new(),
            false => vec![0],
        };
        while let Some(index) = waiting.pop() {
            let bounds = &self.boxes[index];
            if !ray.crosses(bounds, distances.start..end) {
                continue;
            }
            match &bounds.inside {
                Inside::Halves(second) => waiting.extend([*second, index + 1]),
                Inside::Triangles(range) => {
                    for triangle in &self.triangles[range.clone()] {
                        let distance = ray.distance_to(triangle.corners);
                        let is_new = |it: &f32| *it >= distances.start && *it < end;
                        if let Some(distance) = distance.filter(is_new) {
                            end = distance;
                            let face = triangle.face;
                            nearest = Some(RayHit { face, distance });
                        }
                    }
                }
            }
        }
        nearest
    }
}

impl Triangle {
    fn center(&self) -> Vec3 {
        self.corners.iter().sum::<Vec3>() / 3.0
    }
}

fn around(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    let nothing = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    points.fold(nothing, |(low, high), it| (low.min(it), high.max(it)))
}

impl Ray {
    fn crosses(self, bounds: &Bounds, distances: Range<f32>) -> bool {
        let (mut enter, mut leave) = (distances.start, distances.end);
        for axis in 0..3 {
            let (origin, direction) = (self.origin[axis], self.direction[axis]);
            let (low, high) = (bounds.low[axis], bounds.high[axis]);
            if direction == 0.0 {
                if origin < low || origin > high {
                    return false;
                }
                continue;
            }
            let (a, b) = ((low - origin) / direction, (high - origin) / direction);
            enter = enter.max(a.min(b));
            leave = leave.min(a.max(b));
        }
        // Flat boxes are crossed at a single distance, that rounding can miss.
        enter <= leave + leave.abs() * 1e-5
    }

    /// Möller and Trumbore's method.
    fn distance_to(self, [a, b, c]: [Vec3; 3]) -> Option<f32> {
        let (side, other_side) = (b - a, c - a);
        let normal = self.direction.cross(other_side);
        let scale = side.dot(normal);
        if scale == 0.0 {
            return None;
        }
        let from_corner = self.origin - a;
        let u = from_corner.dot(normal) / scale;
        let across = from_corner.cross(side);
        let v = self.direction.dot(across) / scale;
        let is_inside = u >= 0.0 && v >= 0.0 && u + v <= 1.0;
        is_inside.then(|| other_side.dot(across) / scale)
    }
}
