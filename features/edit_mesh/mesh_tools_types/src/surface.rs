use edit_mesh_types::{Domain, EditMesh, triangulate};
use glam::{DVec3, Vec3};

/// How heat spreads on the surface of a mesh. It also gives how much a vertex sticks out of those around
/// it, whatever the size of the triangles.
pub struct Surface {
    /// For each vertex, where its row starts in `cells`. One more marks the end.
    rows: Vec<usize>,
    /// The other vertices of each row, and how well heat goes there.
    cells: Vec<(u32, f64)>,
    /// The part of the surface that belongs to each vertex.
    areas: Vec<f64>,
}

/// How close to the solution is enough, compared to the start.
const PRECISION: f64 = 1e-3;
/// A surface that needs more steps than this stays a little wrong.
const MOST_STEPS: usize = 500;
/// The smallest and the largest slope between two vertices. Thin triangles go past it.
const SLOPES: [f64; 2] = [1e-4, 1e4];

impl Surface {
    /// Reads the triangles of a mesh.
    ///
    /// # Arguments
    ///
    /// * `mesh` - What gives the faces.
    /// * `positions` - Where its vertices are, in meters.
    pub fn new(mesh: &EditMesh, positions: &[Vec3]) -> Self {
        let count = mesh.count(Domain::Vertex);
        let mut links = Vec::new();
        let mut areas = vec![0.0; count];
        for face in mesh.faces() {
            let vertices: Vec<_> = face.vertices().collect();
            let points: Vec<_> = vertices.iter().map(|it| positions[*it as usize]).collect();
            for triangle in triangulate(&points) {
                let corners = triangle.map(|corner| vertices[corner]);
                let points = triangle.map(|corner| points[corner].as_dvec3());
                add_triangle(corners, points, &mut links, &mut areas);
            }
        }
        links.sort_unstable_by_key(|(pair, _)| *pair);
        let mut rows = vec![0; count + 1];
        let mut cells: Vec<(u32, f64)> = Vec::with_capacity(links.len());
        let mut last = None;
        for ([from, to], slope) in links {
            if last == Some([from, to]) {
                cells.last_mut().expect("it was just added").1 += slope;
            } else {
                cells.push((to, slope));
                rows[from as usize + 1] = cells.len();
                last = Some([from, to]);
            }
        }
        for row in 1..rows.len() {
            rows[row] = rows[row].max(rows[row - 1]);
        }
        for (_, slope) in &mut cells {
            *slope = slope.clamp(SLOPES[0], SLOPES[1]);
        }
        Self { rows, cells, areas }
    }

    /// The vertices that a vertex shares a triangle with, and how well heat goes there.
    ///
    /// # Arguments
    ///
    /// * `vertex` - Its position in the mesh.
    pub fn around(&self, vertex: usize) -> &[(u32, f64)] {
        &self.cells[self.rows[vertex]..self.rows[vertex + 1]]
    }

    /// The vertices of each part of the mesh that touches no other one.
    pub fn parts(&self) -> Vec<Vec<usize>> {
        let mut is_seen = vec![false; self.areas.len()];
        let mut parts = Vec::new();
        for start in 0..is_seen.len() {
            if !is_seen[start] {
                parts.push(self.part(start, &mut is_seen));
            }
        }
        parts
    }

    /// The vertices that can be reached from one of them, itself included.
    ///
    /// # Arguments
    ///
    /// * `start` - The first one.
    /// * `is_seen` - For each vertex, whether it is already in a part.
    fn part(&self, start: usize, is_seen: &mut [bool]) -> Vec<usize> {
        is_seen[start] = true;
        let mut part = vec![start];
        let mut next = 0;
        while let Some(vertex) = part.get(next).copied() {
            let around = self.around(vertex).iter().map(|(other, _)| *other as usize);
            part.extend(around.filter(|other| !std::mem::replace(&mut is_seen[*other], true)));
            next += 1;
        }
        part
    }

    /// The heat of each vertex once it does not change anymore, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `pulls` - How strongly each vertex takes the heat of its source, 0 for not at all. Each
    ///   separate part of the mesh needs one that does.
    /// * `sources` - The heat of the source of each vertex.
    pub fn spread(&self, pulls: &[f64], sources: &[f64]) -> Vec<f64> {
        let pulls = pulls.iter().zip(&self.areas);
        let pulls: Vec<_> = pulls.map(|(pull, area)| pull * area).collect();
        let gained = pulls.iter().zip(sources);
        let gained: Vec<_> = gained.map(|(pull, source)| pull * source).collect();
        self.solve(&pulls, &gained, sources.to_vec(), |_| false)
    }

    /// The value of each vertex for which what it loses is what it gains. What it loses is the
    /// difference with those around it, each multiplied by how well heat goes there, and its own value
    /// multiplied by its pull.
    ///
    /// # Arguments
    ///
    /// * `pulls` - The one of each vertex.
    /// * `gained` - What each vertex gains.
    /// * `values` - Where to start from. The closer to the result, the faster.
    /// * `is_held` - Whether a vertex keeps the value that it starts from.
    pub fn solve(
        &self,
        pulls: &[f64],
        gained: &[f64],
        mut values: Vec<f64>,
        is_held: impl Fn(usize) -> bool,
    ) -> Vec<f64> {
        let diagonal: Vec<_> = (0..pulls.len())
            .map(|row| pulls[row] + self.around(row).iter().map(|it| it.1).sum::<f64>())
            .map(|sum| if sum > 0.0 { sum } else { 1.0 })
            .collect();
        let product = |values: &[f64]| {
            let mut lost = self.product(pulls, values);
            let held = lost.iter_mut().enumerate().filter(|(row, _)| is_held(*row));
            held.for_each(|(_, lost)| *lost = 0.0);
            lost
        };
        let mut rest = product(&values);
        for (row, rest) in rest.iter_mut().enumerate() {
            *rest = if is_held(row) {
                0.0
            } else {
                gained[row] - *rest
            };
        }
        let scaled = |rest: &[f64]| -> Vec<f64> {
            rest.iter().zip(&diagonal).map(|it| it.0 / it.1).collect()
        };
        let mut step = scaled(&rest);
        let mut size = dot(&rest, &step);
        let enough = size * PRECISION * PRECISION;
        for _ in 0..MOST_STEPS {
            if size <= enough || size < f64::MIN_POSITIVE {
                break;
            }
            let moved = product(&step);
            let length = size / dot(&step, &moved);
            add(&mut values, &step, length);
            add(&mut rest, &moved, -length);
            let next = scaled(&rest);
            let new_size = dot(&rest, &next);
            let ratio = new_size / size;
            step.iter_mut()
                .zip(&next)
                .for_each(|(old, new)| *old = new + *old * ratio);
            size = new_size;
        }
        values
    }

    /// The part of the surface that belongs to each vertex.
    pub fn areas(&self) -> &[f64] {
        &self.areas
    }

    /// What each vertex loses to those around it and to its source.
    ///
    /// # Arguments
    ///
    /// * `pulls` - How strongly each vertex holds to its source.
    /// * `heat` - The one of each vertex.
    fn product(&self, pulls: &[f64], heat: &[f64]) -> Vec<f64> {
        let rows = (0..heat.len()).map(|row| {
            let around = self.around(row).iter();
            let lost = around.map(|(to, slope)| slope * (heat[row] - heat[*to as usize]));
            pulls[row] * heat[row] + lost.sum::<f64>()
        });
        rows.collect()
    }
}

/// The part of the surface of a mesh that belongs to each vertex. The corners of a face have the same part,
/// however it is cut in triangles.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn vertex_areas(mesh: &EditMesh) -> Vec<f64> {
    let mut areas = vec![0.0; mesh.count(Domain::Vertex)];
    for (index, face) in (0..).zip(mesh.faces()) {
        let area = mesh.face_area_normal(index).as_dvec3().length() / 2.0;
        let part = area / face.len() as f64;
        face.vertices()
            .for_each(|vertex| areas[vertex as usize] += part);
    }
    areas
}

/// Adds what a triangle brings to its three vertices.
///
/// # Arguments
///
/// * `corners` - Its vertices.
/// * `points` - Where they are.
/// * `links` - Gets how well heat goes from a vertex to another, both ways.
/// * `areas` - The surface of each vertex, to complete.
fn add_triangle(
    corners: [u32; 3],
    points: [DVec3; 3],
    links: &mut Vec<([u32; 2], f64)>,
    areas: &mut [f64],
) {
    let double_area = (points[1] - points[0])
        .cross(points[2] - points[0])
        .length();
    for tip in 0..3 {
        let [a, b] = [(tip + 1) % 3, (tip + 2) % 3];
        areas[corners[tip] as usize] += double_area / 6.0;
        let facing = (points[a] - points[tip]).dot(points[b] - points[tip]);
        let slope = facing / double_area.max(f64::MIN_POSITIVE) / 2.0;
        let slope = if slope.is_finite() { slope } else { 0.0 };
        links.push(([corners[a], corners[b]], slope));
        links.push(([corners[b], corners[a]], slope));
    }
}

/// The product of two lists of numbers.
///
/// # Arguments
///
/// * `a` - The first list.
/// * `b` - Another one with the same length.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Adds a list of numbers to another one.
///
/// # Arguments
///
/// * `to` - The one that changes.
/// * `other` - What to add.
/// * `ratio` - Multiplies `other` first.
fn add(to: &mut [f64], other: &[f64], ratio: f64) {
    to.iter_mut()
        .zip(other)
        .for_each(|(to, other)| *to += other * ratio);
}
