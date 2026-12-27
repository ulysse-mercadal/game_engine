use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use std::ops::Range;

/// Triangles in a box that is not cut again.
const SMALLEST: usize = 4;

/// Finds fast where rays meet a mesh, and its closest place. It is only right until the mesh changes.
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
    vertices: [u32; 3],
    face: u32,
}

/// Where a ray meets a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RayHit {
    pub face: u32,
    /// For a direction of length 1.
    pub distance: f32,
}

/// A place on a triangle of a mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfacePoint {
    pub face: u32,
    pub place: Vec3,
    /// The vertices of the triangle.
    pub vertices: [u32; 3],
    /// How close the place is to each of them. Their sum is 1.
    pub shares: [f32; 3],
}

impl SurfacePoint {
    /// What is there of something that each vertex has.
    ///
    /// # Arguments
    ///
    /// * `values` - The value of each vertex.
    pub fn mix(&self, values: &[Vec3]) -> Vec3 {
        let vertices = self.vertices.iter().zip(self.shares);
        vertices
            .map(|(vertex, share)| values[*vertex as usize] * share)
            .sum()
    }

    /// The closest place of the same triangle to another place.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh that has the triangle.
    /// * `place` - Where to look from.
    #[must_use]
    pub fn moved_to(&self, mesh: &EditMesh, place: Vec3) -> Self {
        let triangle = Triangle {
            corners: self.vertices.map(|vertex| mesh.position(vertex)),
            vertices: self.vertices,
            face: self.face,
        };
        triangle.nearest(place)
    }
}

/// A line that starts somewhere and never ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    /// Distances are counted in its length.
    pub direction: Vec3,
}

impl MeshRays {
    /// Sorts the triangles of a mesh in boxes. Hidden faces are left out: rays go
    /// through them.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn new(mesh: &EditMesh) -> Self {
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        Self::of_faces(mesh, |face| {
            hidden.is_none_or(|hidden| !hidden[face as usize])
        })
    }

    /// The same with all the faces: what the user hides to edit a mesh is still there for the others.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn whole(mesh: &EditMesh) -> Self {
        Self::of_faces(mesh, |_| true)
    }

    /// The edges, to look for the closest place on them. What is found has the number of an edge instead of
    /// the one of a face.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    pub fn edges(mesh: &EditMesh) -> Self {
        let lines = (0..).zip(mesh.edges()).map(|(edge, [a, b])| {
            let vertices = [*a, *b, *b];
            Triangle {
                corners: vertices.map(|vertex| mesh.position(vertex)),
                vertices,
                face: edge,
            }
        });
        Self::of_triangles(lines.collect())
    }

    /// The same for triangles that are not in a mesh. What is found has the number of a triangle instead of the one of a
    /// face.
    ///
    /// # Arguments
    ///
    /// * `places` - Where the vertices are.
    /// * `triangles` - The vertices of each triangle.
    pub fn of(places: &[Vec3], triangles: impl IntoIterator<Item = [u32; 3]>) -> Self {
        let triangles = (0..).zip(triangles).map(|(face, vertices)| Triangle {
            corners: vertices.map(|vertex| places[vertex as usize]),
            vertices,
            face,
        });
        Self::of_triangles(triangles.collect())
    }

    /// Sorts the triangles of some faces in boxes.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `is_there` - Whether to take a face.
    fn of_faces(mesh: &EditMesh, is_there: impl Fn(u32) -> bool) -> Self {
        let faces = (0..mesh.count(Domain::Face) as u32).filter(|face| is_there(*face));
        let triangles = faces.flat_map(|face| {
            let vertices: Vec<_> = mesh.face(face).vertices().collect();
            let points: Vec<_> = vertices.iter().map(|it| mesh.position(*it)).collect();
            let triangles = mesh.face_triangles(face).into_iter();
            let triangles = triangles.map(|corners| Triangle {
                corners: corners.map(|corner| points[corner]),
                vertices: corners.map(|corner| vertices[corner]),
                face,
            });
            triangles.collect::<Vec<_>>()
        });
        Self::of_triangles(triangles.collect())
    }

    /// Sorts triangles in boxes.
    ///
    /// # Arguments
    ///
    /// * `triangles` - The triangles.
    fn of_triangles(triangles: Vec<Triangle>) -> Self {
        let mut rays = Self {
            triangles,
            boxes: Vec::new(),
        };
        if !rays.triangles.is_empty() {
            rays.add_box(0..rays.triangles.len());
        }
        rays
    }

    /// Adds the box around some triangles, then cuts it in two until few of them are
    /// left in each.
    ///
    /// # Arguments
    ///
    /// * `range` - The positions of the triangles.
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

    /// The first face that a ray meets, on either side, or `None` if it meets none.
    ///
    /// # Arguments
    ///
    /// * `origin` - Where the ray starts.
    /// * `direction` - Where it goes. Distances are counted in its length.
    /// * `distances` - The distances to look at.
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
            if !ray.crosses([bounds.low, bounds.high], distances.start..end) {
                continue;
            }
            match &bounds.inside {
                Inside::Halves(second) => waiting.extend([*second, index + 1]),
                Inside::Triangles(range) => {
                    let hits = self.hits_in(ray, range, distances.start..end);
                    if let Some(hit) = hits.min_by(|a, b| a.distance.total_cmp(&b.distance)) {
                        end = hit.distance;
                        nearest = Some(hit);
                    }
                }
            }
        }
        nearest
    }

    /// All the faces that a ray meets, on either side, in no order. A face is there once for each of its
    /// triangles that the ray meets.
    ///
    /// # Arguments
    ///
    /// * `origin` - Where the ray starts.
    /// * `direction` - Where it goes. Distances are counted in its length.
    /// * `distances` - The distances to look at.
    pub fn all_hits(&self, origin: Vec3, direction: Vec3, distances: Range<f32>) -> Vec<RayHit> {
        let ray = Ray { origin, direction };
        let mut hits = Vec::new();
        let mut waiting: Vec<_> = (0..self.boxes.len().min(1)).collect();
        while let Some(index) = waiting.pop() {
            let bounds = &self.boxes[index];
            if !ray.crosses([bounds.low, bounds.high], distances.clone()) {
                continue;
            }
            match &bounds.inside {
                Inside::Halves(second) => waiting.extend([*second, index + 1]),
                Inside::Triangles(range) => {
                    hits.extend(self.hits_in(ray, range, distances.clone()))
                }
            }
        }
        hits
    }

    /// The closest place of the surface. `None` if nothing is near enough.
    ///
    /// # Arguments
    ///
    /// * `place` - Where to look from.
    /// * `longest` - How far to look.
    pub fn nearest(&self, place: Vec3, longest: f32) -> Option<SurfacePoint> {
        let mut nearest = None;
        let mut closest = longest * longest;
        let distance = |index: usize| {
            let bounds = &self.boxes[index];
            place.distance_squared(place.clamp(bounds.low, bounds.high))
        };
        let mut waiting: Vec<_> = (0..self.boxes.len().min(1))
            .map(|index| (index, distance(index)))
            .collect();
        while let Some((index, far)) = waiting.pop() {
            if far > closest {
                continue;
            }
            match &self.boxes[index].inside {
                Inside::Halves(second) => {
                    let mut halves = [index + 1, *second].map(|half| (half, distance(half)));
                    halves.sort_by(|one, other| other.1.total_cmp(&one.1));
                    waiting.extend(halves);
                }
                Inside::Triangles(range) => {
                    let points = self.triangles[range.clone()].iter();
                    let points = points.map(|triangle| {
                        let point = triangle.nearest(place);
                        (point.place.distance_squared(place), point)
                    });
                    let found = points.min_by(|one, other| one.0.total_cmp(&other.0));
                    let is_closer = |far: f32| far < closest || nearest.is_none() && far <= closest;
                    if let Some((far, point)) = found.filter(|(far, _)| is_closer(*far)) {
                        closest = far;
                        nearest = Some(point);
                    }
                }
            }
        }
        nearest
    }

    /// The triangles that a ray meets among those of a box.
    ///
    /// # Arguments
    ///
    /// * `ray` - The ray.
    /// * `range` - The positions of the triangles.
    /// * `distances` - The distances to look at.
    fn hits_in(
        &self,
        ray: Ray,
        range: &Range<usize>,
        distances: Range<f32>,
    ) -> impl Iterator<Item = RayHit> {
        self.triangles[range.clone()]
            .iter()
            .filter_map(move |triangle| {
                let distance = ray.distance_to(triangle.corners)?;
                let face = triangle.face;
                distances
                    .contains(&distance)
                    .then_some(RayHit { face, distance })
            })
    }
}

impl Triangle {
    fn center(&self) -> Vec3 {
        self.corners.iter().sum::<Vec3>() / 3.0
    }

    /// The closest place of the triangle.
    ///
    /// # Arguments
    ///
    /// * `place` - Where to look from.
    fn nearest(&self, place: Vec3) -> SurfacePoint {
        let [a, b, c] = self.corners;
        let normal = (b - a).cross(c - a);
        let double_area = normal.length_squared();
        let shares = [[b, c], [c, a], [a, b]];
        let shares =
            shares.map(|[from, to]| (to - from).cross(place - from).dot(normal) / double_area);
        let is_inside = double_area > 0.0 && shares.iter().all(|share| *share >= 0.0);
        let shares = match is_inside {
            true => shares,
            false => self.nearest_on_sides(place),
        };
        let corners = self.corners.iter().zip(shares);
        SurfacePoint {
            face: self.face,
            place: corners.map(|(corner, share)| *corner * share).sum(),
            vertices: self.vertices,
            shares,
        }
    }

    /// The closest place of the three sides, as how close it is to each corner.
    ///
    /// # Arguments
    ///
    /// * `place` - Where to look from.
    fn nearest_on_sides(&self, place: Vec3) -> [f32; 3] {
        let sides = [0, 1, 2].map(|start: usize| {
            let end = (start + 1) % 3;
            let [from, to] = [self.corners[start], self.corners[end]];
            let along = to - from;
            let share = (place - from).dot(along) / along.length_squared().max(f32::MIN_POSITIVE);
            let share = share.clamp(0.0, 1.0);
            let mut shares = [0.0; 3];
            shares[start] = 1.0 - share;
            shares[end] = share;
            (from.lerp(to, share).distance_squared(place), shares)
        });
        let nearest = sides
            .into_iter()
            .min_by(|one, other| one.0.total_cmp(&other.0));
        nearest.map_or([1.0, 0.0, 0.0], |(_, shares)| shares)
    }
}

/// The lowest and the highest corner of the box around some points.
///
/// # Arguments
///
/// * `points` - The points.
fn around(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    let nothing = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    points.fold(nothing, |(low, high), it| (low.min(it), high.max(it)))
}

impl Ray {
    /// Whether the ray goes through a box. It accepts a little more than that, because
    /// a flat box is crossed at a single distance, that rounding can miss.
    ///
    /// # Arguments
    ///
    /// * `lowest` - The lowest corner of the box.
    /// * `highest` - The highest one.
    /// * `distances` - The distances to look at.
    pub fn crosses(self, [lowest, highest]: [Vec3; 2], distances: Range<f32>) -> bool {
        let (mut enter, mut leave) = (distances.start, distances.end);
        for axis in 0..3 {
            let (origin, direction) = (self.origin[axis], self.direction[axis]);
            let (low, high) = (lowest[axis], highest[axis]);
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
        enter <= leave + leave.abs() * 1e-5
    }

    /// How far the ray meets a triangle, on either side, with the method of Möller and
    /// Trumbore. `None` if it does not. It can be negative, behind the origin.
    ///
    /// # Arguments
    ///
    /// * `a` - The first corner of the triangle.
    /// * `b` - The second corner.
    /// * `c` - The third corner.
    pub fn distance_to(self, [a, b, c]: [Vec3; 3]) -> Option<f32> {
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
