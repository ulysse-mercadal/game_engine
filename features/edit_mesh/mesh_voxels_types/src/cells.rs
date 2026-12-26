use crate::samples::Samples;
use crate::{Shape, VoxelError, Voxels};
use edit_mesh_types::{EditMesh, LARGEST, MeshBuilder, Mix};
use glam::{Mat3, Vec3};
use mesh_tools_types::{MeshRays, SurfacePoint};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The cells between the points of the samples, that have a point at each of their eight corners.
///
/// A corner has a bit for each axis where it is on the high side. An edge has the number of its axis times
/// four, plus one if it is on the high side of the next axis, plus two for the one after.
pub struct Cells<'a> {
    mesh: &'a EditMesh,
    /// Finds the closest place of the mesh, once a hole needs it.
    rays: OnceLock<MeshRays>,
    samples: &'a Samples,
    voxels: &'a Voxels,
    builder: MeshBuilder<'a>,
    /// For each choice of the corners that are inside.
    shapes: Vec<Shapes>,
    /// The vertex of each sheet of each cell.
    vertices: HashMap<(usize, u8), u32>,
}

const EDGES: usize = 12;
/// How many corners a face has.
const CORNERS: usize = 4;
/// For an edge that no surface goes through.
const NOTHING: u8 = u8::MAX;

/// The surface in a cell: for each edge, the lowest edge of the sheet that goes through it.
type Sheets = [u8; EDGES];

/// The surfaces that a cell can have.
struct Shapes {
    sheets: Sheets,
    /// A side whose four edges are in the same sheet, with the sheets where it links them the other way. If the
    /// cell on the other side has the same, four faces would meet between both cells.
    other: Option<(usize, Sheets)>,
}

impl Shapes {
    /// Those for some corners.
    ///
    /// # Arguments
    ///
    /// * `inside` - A bit for each corner that is inside.
    fn new(inside: u8) -> Self {
        let is_inside = |corner: usize| inside >> corner & 1 == 1;
        let sheets = sheets(is_inside, None);
        let is_narrow = |side: &usize| match links(*side, is_inside, false)[..] {
            [[one, _], [other, _]] => sheets[one] == sheets[other],
            _ => false,
        };
        let side = (0..6).find(is_narrow);
        Self {
            sheets,
            other: side.map(|side| (side, self::sheets(is_inside, Some(side)))),
        }
    }
}

/// Where the surface goes through the edge of a cell.
struct Crossing {
    place: Vec3,
    normal: Vec3,
    from: Mix,
}

impl<'a> Cells<'a> {
    /// Gets ready to make the surface.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The first mesh.
    /// * `samples` - The points that are inside of it.
    /// * `voxels` - What to make.
    pub fn new(mesh: &'a EditMesh, samples: &'a Samples, voxels: &'a Voxels) -> Self {
        Self {
            mesh,
            rays: OnceLock::new(),
            samples,
            voxels,
            builder: MeshBuilder::new(mesh),
            shapes: (0..=u8::MAX).map(Shapes::new).collect(),
            vertices: HashMap::new(),
        }
    }

    /// The surface between the points that are inside and the others: a face for each pair of neighbors that
    /// it goes between.
    ///
    /// # Errors
    ///
    /// Fails if there are too many.
    pub fn surface(mut self) -> Result<EditMesh, VoxelError> {
        let [columns, rows, layers] = self.samples.counts;
        for layer in 0..layers {
            if self.builder.face_count() * CORNERS > LARGEST {
                return Err(VoxelError::too_large());
            }
            for row in 0..rows {
                for column in 0..columns {
                    self.add_faces([column, row, layer]);
                }
            }
        }
        Ok(self.builder.finish())
    }

    /// Adds the faces between a point and the next one along each axis.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    fn add_faces(&mut self, point: [usize; 3]) {
        let is_inside = self.samples.is_inside(point);
        for axis in 0..3 {
            let mut next = point;
            next[axis] += 1;
            if next[axis] == self.samples.counts[axis] || self.samples.is_inside(next) == is_inside
            {
                continue;
            }
            let mut corners = [[1, 1], [0, 1], [0, 0], [1, 0]].map(|back| {
                let mut cell = point;
                cell[(axis + 1) % 3] -= back[0];
                cell[(axis + 2) % 3] -= back[1];
                self.vertex(cell, axis * EDGES / 3 + back[0] + 2 * back[1])
            });
            if !is_inside {
                corners.reverse();
            }
            let hit = self.samples.hit(point, axis);
            let face = hit.map(|hit| self.samples.triangles[hit.triangle as usize].face);
            let face = face.or_else(|| {
                let place = self.samples.place(point).midpoint(self.samples.place(next));
                self.nearest(place).map(|nearest| nearest.face)
            });
            let corners = corners.map(|corner| (corner, Mix::nothing()));
            self.builder
                .face(corners, face.map_or(Mix::nothing(), Mix::copy));
        }
    }

    /// The closest place of the mesh, for what closes a hole.
    ///
    /// # Arguments
    ///
    /// * `place` - Where to look from.
    fn nearest(&self, place: Vec3) -> Option<SurfacePoint> {
        let rays = self.rays.get_or_init(|| MeshRays::whole(self.mesh));
        rays.nearest(place, f32::INFINITY)
    }

    /// The vertex of the sheet that goes through an edge of a cell.
    ///
    /// # Arguments
    ///
    /// * `cell` - The lowest corner of the cell.
    /// * `edge` - The edge.
    fn vertex(&mut self, cell: [usize; 3], edge: usize) -> u32 {
        let sheets = self.sheets(cell);
        let key = (self.samples.index(cell), sheets[edge]);
        if let Some(vertex) = self.vertices.get(&key) {
            return *vertex;
        }
        let edges = (0..EDGES).filter(|other| sheets[*other] == sheets[edge]);
        let crossings: Vec<_> = edges.map(|edge| self.crossing(cell, edge)).collect();
        let place = self.place(cell, &crossings);
        let mut from = Mix::blend(crossings.into_iter().map(|crossing| (crossing.from, 1.0)));
        if from == Mix::nothing()
            && let Some(nearest) = self.nearest(place)
        {
            from = Mix::weighted(nearest.vertices.into_iter().zip(nearest.shares));
        }
        let vertex = self.builder.vertex(place, from);
        self.vertices.insert(key, vertex);
        vertex
    }

    /// The sheets of a cell.
    ///
    /// # Arguments
    ///
    /// * `cell` - The lowest corner of the cell.
    fn sheets(&self, cell: [usize; 3]) -> Sheets {
        let shapes = self.shapes(cell);
        let Some((side, other)) = &shapes.other else {
            return shapes.sheets;
        };
        let axis = side % 3;
        let mut neighbor = cell;
        neighbor[axis] = match side / 3 {
            0 => neighbor[axis].wrapping_sub(1),
            _ => neighbor[axis] + 1,
        };
        if neighbor[axis] >= self.samples.counts[axis] - 1 {
            return shapes.sheets;
        }
        let facing = self.shapes(neighbor).other.as_ref();
        match facing.is_some_and(|(facing, _)| *facing == (side + 3) % 6) {
            true => *other,
            false => shapes.sheets,
        }
    }

    /// The surfaces that a cell can have.
    ///
    /// # Arguments
    ///
    /// * `cell` - The lowest corner of the cell.
    fn shapes(&self, cell: [usize; 3]) -> &Shapes {
        let corners = (0..8).filter(|corner| self.samples.is_inside(end(cell, *corner)));
        &self.shapes[corners.map(|corner| 1 << corner).sum::<usize>()]
    }

    /// Where the surface goes through an edge of a cell.
    ///
    /// # Arguments
    ///
    /// * `cell` - The lowest corner of the cell.
    /// * `edge` - The edge.
    fn crossing(&self, cell: [usize; 3], edge: usize) -> Crossing {
        let (axis, [low, _]) = ends(edge);
        let point = end(cell, low);
        let mut place = self.samples.place(point);
        let Some(hit) = self.samples.hit(point, axis) else {
            place[axis] += self.samples.size / 2.0;
            return Crossing {
                place,
                normal: Vec3::ZERO,
                from: Mix::nothing(),
            };
        };
        place[axis] = hit.along;
        let triangle = &self.samples.triangles[hit.triangle as usize];
        let [a, b, c] = triangle.places;
        Crossing {
            place,
            normal: (b - a).cross(c - a).normalize_or_zero(),
            from: Mix::weighted(triangle.vertices.into_iter().zip(hit.shares)),
        }
    }

    /// Where the vertex of a sheet goes.
    ///
    /// # Arguments
    ///
    /// * `cell` - The lowest corner of its cell.
    /// * `crossings` - Where the sheet goes through the edges of the cell.
    fn place(&self, cell: [usize; 3], crossings: &[Crossing]) -> Vec3 {
        let low = self.samples.place(cell);
        let middle = crossings.iter().map(|it| it.place).sum::<Vec3>() / crossings.len() as f32;
        match self.voxels.shape {
            Shape::Blocks => low + self.samples.size / 2.0,
            Shape::Smooth => middle,
            Shape::Sharp => {
                let corner = corner(crossings, middle, self.voxels.sharpness);
                corner.clamp(low, low + self.samples.size)
            }
        }
    }
}

/// The place that is the closest to all the planes of the surface around a cell. This is the method of Ju,
/// Losasso, Schaefer and Warren in "Dual contouring of Hermite data".
///
/// # Arguments
///
/// * `crossings` - Places of the surface, with where it looks.
/// * `middle` - The middle of these places.
/// * `sharpness` - How far to go from the middle, from 0 to 1.
fn corner(crossings: &[Crossing], middle: Vec3, sharpness: f32) -> Vec3 {
    /// Keeps the corner near the middle along the directions that no plane tells.
    const LEAST: f32 = 0.005;
    let mut planes = Mat3::from_diagonal(Vec3::splat(LEAST));
    let mut pulls = Vec3::ZERO;
    for crossing in crossings {
        let normal = crossing.normal;
        planes += Mat3::from_cols(normal * normal.x, normal * normal.y, normal * normal.z);
        pulls += normal * normal.dot(crossing.place - middle);
    }
    middle + planes.inverse() * pulls * sharpness.clamp(0.0, 1.0)
}

/// The point at a corner of a cell.
///
/// # Arguments
///
/// * `cell` - The lowest corner of the cell.
/// * `corner` - The number of the corner.
fn end(cell: [usize; 3], corner: usize) -> [usize; 3] {
    [0, 1, 2].map(|axis| cell[axis] + (corner >> axis & 1))
}

/// The axis of an edge of a cell, and its two corners.
///
/// # Arguments
///
/// * `edge` - The edge.
fn ends(edge: usize) -> (usize, [usize; 2]) {
    let axis = edge / 4;
    let low = (edge & 1) << ((axis + 1) % 3) | (edge >> 1 & 1) << ((axis + 2) % 3);
    (axis, [low, low | 1 << axis])
}

/// The sheets of a cell. They do not touch each other, for the surface to have an inside and an outside
/// everywhere.
///
/// # Arguments
///
/// * `is_inside` - Whether a corner is inside.
/// * `other` - A side that links its edges the other way.
fn sheets(is_inside: impl Fn(usize) -> bool + Copy, other: Option<usize>) -> Sheets {
    let mut sheets = [NOTHING; EDGES];
    for (edge, sheet) in sheets.iter_mut().enumerate() {
        let (_, ends) = ends(edge);
        if is_inside(ends[0]) != is_inside(ends[1]) {
            *sheet = edge as u8;
        }
    }
    let links = (0..6).flat_map(|side| links(side, is_inside, other == Some(side)));
    for [one, other] in links {
        let [one, other] = [sheets[one], sheets[other]];
        let same = sheets.iter_mut().filter(|sheet| **sheet == one.max(other));
        same.for_each(|sheet| *sheet = one.min(other));
    }
    sheets
}

/// The edges around a side of a cell that a line of the surface links. If all of them are crossed, the lines
/// go around the corners that are inside.
///
/// # Arguments
///
/// * `side` - The axis that the side looks along, plus three for the high side.
/// * `is_inside` - Whether a corner is inside.
/// * `is_other` - Makes these lines go around the corners that are outside.
fn links(side: usize, is_inside: impl Fn(usize) -> bool + Copy, is_other: bool) -> Vec<[usize; 2]> {
    let axis = side % 3;
    let [across, up] = [(axis + 1) % 3, (axis + 2) % 3];
    let base = (side / 3) << axis;
    let corners = [0, 1 << across, 1 << across | 1 << up, 1 << up].map(|corner| base | corner);
    let edge = |place: usize| {
        let ends = [corners[place % 4], corners[(place + 1) % 4]];
        let found = (0..EDGES).find(|edge| {
            let (_, [low, high]) = self::ends(*edge);
            low == ends[0].min(ends[1]) && high == ends[0].max(ends[1])
        });
        (
            found.unwrap_or_default(),
            is_inside(ends[0]) != is_inside(ends[1]),
        )
    };
    let edges = [0, 1, 2, 3].map(edge);
    let crossed: Vec<_> = edges.iter().filter(|(_, is_crossed)| *is_crossed).collect();
    match crossed.len() {
        2 => vec![[crossed[0].0, crossed[1].0]],
        4 => {
            let inside = (0..4).filter(|corner| is_inside(corners[*corner]) != is_other);
            inside
                .map(|corner| [edges[(corner + 3) % 4].0, edges[corner].0])
                .collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This is what makes it enough to link the edges of one side the other way.
    #[test]
    fn a_cell_has_a_single_narrow_side_that_can_be_cut() {
        for inside in 0..=u8::MAX {
            let is_inside = |corner: usize| inside >> corner & 1 == 1;
            let Some((side, other)) = Shapes::new(inside).other else {
                continue;
            };
            let crossed = |side: &usize| links(*side, is_inside, false).len() == 2;
            assert_eq!((0..6).filter(crossed).count(), 1, "{inside:08b}");
            let [[one, _], [two, _]] = links(side, is_inside, true)[..] else {
                panic!("{inside:08b} has no narrow side");
            };
            assert_ne!(other[one], other[two], "{inside:08b}");
        }
    }
}
