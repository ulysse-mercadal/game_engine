use edit_mesh_types::{Domain, EditMesh};
use glam::{DVec2, Vec3};
use mesh_tools_types::in_parallel;
use modeling_types::ModifierError;

/// More points than this take too much memory.
const MOST_POINTS: f32 = 3e7;
/// The same for the places where the lines along an axis meet the mesh.
const MOST_HITS: usize = 10_000_000;

/// A triangle of the mesh.
pub struct Triangle {
    pub vertices: [u32; 3],
    pub places: [Vec3; 3],
    pub face: u32,
}

/// Points at regular places around a mesh, that know whether they are inside of it.
pub struct Samples {
    pub triangles: Vec<Triangle>,
    /// Where the first point is.
    low: Vec3,
    /// From a point to the next one.
    pub size: f32,
    /// How many points there are along each axis.
    pub counts: [usize; 3],
    is_inside: Vec<bool>,
    /// The lines that go through the points, along each axis.
    lines: Vec<Lines>,
}

/// Where lines along an axis meet the triangles.
struct Lines {
    /// For each line, where its first hit is. One more marks the end.
    starts: Vec<u32>,
    /// Along each line, the lowest first.
    hits: Vec<Hit>,
}

/// Where a line meets a triangle.
#[derive(Clone, Copy)]
pub struct Hit {
    line: u32,
    /// The place along the axis.
    pub along: f32,
    pub triangle: u32,
    /// How close it is to each corner of the triangle. Their sum is 1.
    pub shares: [f32; 3],
    /// Whether the line goes in the mesh there, from low to high.
    goes_in: bool,
}

impl Samples {
    /// Looks at which points are inside of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh, with at least one face.
    /// * `size` - From a point to the next one.
    ///
    /// # Errors
    ///
    /// Fails if there are too many points, or if none is inside.
    pub fn new(mesh: &EditMesh, size: f32) -> Result<Self, ModifierError> {
        let triangles = triangles(mesh);
        let places = triangles.iter().flat_map(|triangle| triangle.places);
        let low = places.clone().reduce(Vec3::min).unwrap_or_default();
        let high = places.reduce(Vec3::max).unwrap_or_default();
        let cubes = ((high - low) / size).ceil().max(Vec3::ONE);
        let count = (cubes + 2.0).element_product();
        let is_right = size > 0.0 && count <= MOST_POINTS;
        if !is_right {
            return Err(ModifierError::new("the size is too small for this mesh"));
        }
        let mut samples = Self {
            triangles,
            low: low.midpoint(high) - (cubes + 1.0) / 2.0 * size,
            size,
            counts: (cubes + 2.0).to_array().map(|count| count as usize),
            is_inside: Vec::new(),
            lines: Vec::new(),
        };
        let lines = in_parallel(3, |axis| samples.lines(axis)).into_iter();
        samples.lines = lines
            .collect::<Option<_>>()
            .ok_or_else(ModifierError::too_large)?;
        samples.is_inside = samples.inside();
        if !samples.is_inside.contains(&true) {
            return Err(ModifierError::new("the mesh has no volume of this size"));
        }
        Ok(samples)
    }

    /// Where a point is.
    ///
    /// # Arguments
    ///
    /// * `point` - Its position along each axis, among the others.
    pub fn place(&self, point: [usize; 3]) -> Vec3 {
        self.low + Vec3::from_array(point.map(|index| index as f32)) * self.size
    }

    /// The number of a point.
    ///
    /// # Arguments
    ///
    /// * `point` - Its position along each axis, among the others.
    pub fn index(&self, point: [usize; 3]) -> usize {
        point[0] + self.counts[0] * (point[1] + self.counts[1] * point[2])
    }

    /// Whether a point is inside of the mesh.
    ///
    /// # Arguments
    ///
    /// * `point` - Its position along each axis, among the others.
    pub fn is_inside(&self, point: [usize; 3]) -> bool {
        self.is_inside[self.index(point)]
    }

    /// Where the surface is between a point and the next one. `None` if no triangle is there.
    ///
    /// # Arguments
    ///
    /// * `point` - The position of the point along each axis, among the others.
    /// * `axis` - The one that goes to the next point.
    pub fn hit(&self, point: [usize; 3], axis: usize) -> Option<&Hit> {
        let lines = &self.lines[axis];
        let line = self.line(point, axis);
        let hits = &lines.hits[lines.starts[line] as usize..lines.starts[line + 1] as usize];
        let start = self.place(point)[axis];
        let first = hits.partition_point(|hit| hit.along < start);
        hits.get(first).filter(|hit| hit.along <= start + self.size)
    }

    /// The number of the line that goes through a point.
    ///
    /// # Arguments
    ///
    /// * `point` - The position of the point along each axis, among the others.
    /// * `axis` - The one that the line follows.
    fn line(&self, point: [usize; 3], axis: usize) -> usize {
        let [across, up] = [(axis + 1) % 3, (axis + 2) % 3];
        point[across] + self.counts[across] * point[up]
    }

    /// Finds where the lines along an axis meet the triangles. `None` if they do too many times.
    ///
    /// # Arguments
    ///
    /// * `axis` - The axis.
    fn lines(&self, axis: usize) -> Option<Lines> {
        let mut hits = Vec::new();
        for triangle in 0..self.triangles.len() {
            self.add_hits(axis, triangle, &mut hits);
            if hits.len() > MOST_HITS {
                return None;
            }
        }
        hits.sort_unstable_by(|one: &Hit, other| {
            let along = || one.along.total_cmp(&other.along);
            one.line.cmp(&other.line).then_with(along)
        });
        let count = self.counts[(axis + 1) % 3] * self.counts[(axis + 2) % 3];
        let mut starts = vec![0; count + 1];
        hits.iter()
            .for_each(|hit| starts[hit.line as usize + 1] += 1);
        (1..starts.len()).for_each(|line| starts[line] += starts[line - 1]);
        Some(Lines { starts, hits })
    }

    /// Finds the lines along an axis that meet a triangle.
    ///
    /// # Arguments
    ///
    /// * `axis` - The axis.
    /// * `triangle` - The number of the triangle.
    /// * `hits` - Where to add them.
    fn add_hits(&self, axis: usize, triangle: usize, hits: &mut Vec<Hit>) {
        let places = self.triangles[triangle].places;
        let [across, up] = [(axis + 1) % 3, (axis + 2) % 3];
        let flat = places.map(|it| DVec2::new(f64::from(it[across]), f64::from(it[up])));
        let range = |side: usize| {
            let sides = places.map(|place| place[side]);
            let [low, high] = [
                sides.into_iter().fold(f32::MAX, f32::min),
                sides.into_iter().fold(f32::MIN, f32::max),
            ];
            let index = |place: f32| (place - self.low[side]) / self.size;
            index(low).floor().max(0.0) as usize
                ..=(index(high).ceil() as usize).min(self.counts[side] - 1)
        };
        for row in range(up) {
            for column in range(across) {
                let mut point = [0; 3];
                [point[across], point[up]] = [column, row];
                let place = self.place(point);
                let place = DVec2::new(f64::from(place[across]), f64::from(place[up]));
                let Some((goes_in, shares)) = crossing(flat, place) else {
                    continue;
                };
                let along = places.iter().zip(shares);
                hits.push(Hit {
                    line: self.line(point, axis) as u32,
                    along: along.map(|(place, share)| place[axis] * share).sum(),
                    triangle: triangle as u32,
                    shares,
                    goes_in,
                });
            }
        }
    }

    /// Whether each point is inside: most of the three lines that go through it have to say so.
    fn inside(&self) -> Vec<bool> {
        let mut votes = vec![0_i8; self.counts.iter().product()];
        for (axis, lines) in self.lines.iter().enumerate() {
            let [across, up] = [(axis + 1) % 3, (axis + 2) % 3];
            let columns = self.counts[across];
            for (line, ends) in lines.starts.windows(2).enumerate() {
                let hits = &lines.hits[ends[0] as usize..ends[1] as usize];
                let mut point = [0; 3];
                [point[across], point[up]] = [line % columns, line / columns];
                self.vote(hits, point, axis, &mut votes);
            }
        }
        votes.into_iter().map(|votes| votes > 0).collect()
    }

    /// Tells the points of a line whether they are inside. If the line does not go out as many times as it goes
    /// in, some faces look the wrong way, and it goes in and out in turn. If it meets an odd number of faces,
    /// it goes through a hole, and says nothing.
    ///
    /// # Arguments
    ///
    /// * `hits` - Where the line meets the mesh.
    /// * `point` - The first point of the line.
    /// * `axis` - The one that the line follows.
    /// * `votes` - The number of lines that say that each point is inside, less those that do not.
    fn vote(&self, hits: &[Hit], mut point: [usize; 3], axis: usize, votes: &mut [i8]) {
        let ways = hits.iter().map(|hit| if hit.goes_in { 1 } else { -1 });
        let is_right = ways.sum::<i32>() == 0;
        if !hits.len().is_multiple_of(2) {
            return;
        }
        let mut hits = hits.iter().peekable();
        let mut depth = 0;
        for index in 0..self.counts[axis] {
            point[axis] = index;
            let place = self.place(point)[axis];
            while let Some(hit) = hits.next_if(|hit| hit.along < place) {
                depth = match is_right {
                    true if hit.goes_in => depth + 1,
                    true => depth - 1,
                    false => 1 - depth,
                };
            }
            votes[self.index(point)] += if depth == 0 { -1 } else { 1 };
        }
    }
}

/// The triangles of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn triangles(mesh: &EditMesh) -> Vec<Triangle> {
    let faces = 0..mesh.count(Domain::Face) as u32;
    let triangles = faces.flat_map(|face| {
        let vertices: Vec<_> = mesh.face(face).vertices().collect();
        let triangles = mesh.face_triangles(face).into_iter().map(|corners| {
            let vertices = corners.map(|corner| vertices[corner]);
            Triangle {
                vertices,
                places: vertices.map(|vertex| mesh.position(vertex)),
                face,
            }
        });
        triangles.collect::<Vec<_>>()
    });
    triangles.collect()
}

/// Whether a line goes in the mesh through a triangle, and how close it is to each corner. `None` if it goes
/// beside.
///
/// A line that goes through an edge is always on the same side of it, whichever triangle is asked. So it
/// meets a single one of those that share the edge.
///
/// # Arguments
///
/// * `corners` - Those of the triangle, seen along the line.
/// * `place` - Where the line is.
fn crossing(corners: [DVec2; 3], place: DVec2) -> Option<(bool, [f32; 3])> {
    let sides = [[1, 2], [2, 0], [0, 1]].map(|[from, to]| {
        let [from, to] = [corners[from], corners[to]];
        let is_turned = (from.x, from.y) > (to.x, to.y);
        let [low, high] = if is_turned { [to, from] } else { [from, to] };
        let side = (high - low).perp_dot(place - low);
        ((side >= 0.0) != is_turned, side.abs())
    });
    let is_left = sides[0].0;
    if sides.iter().any(|(is_other, _)| *is_other != is_left) {
        return None;
    }
    let total: f64 = sides.iter().map(|(_, size)| size).sum();
    let shares = sides.map(|(_, size)| (size / total) as f32);
    let shares = if total > 0.0 { shares } else { [1.0 / 3.0; 3] };
    Some((!is_left, shares))
}
