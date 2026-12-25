use crate::common::is_hidden;
use crate::drawing::Drawing;
use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec3;
use mesh_tools_types::{FlatFace, Selection};
use std::collections::HashSet;

/// Two faces whose normals are closer than this never cross, or cover each other.
const PARALLEL: f32 = 1e-6;

/// The selected faces and the others that may go through each other.
pub struct Crossings<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    /// A selected face, then another one. The boxes around them touch.
    pairs: Vec<[u32; 2]>,
    faces: HashSet<u32>,
}

/// The box around a face.
#[derive(Clone, Copy)]
struct Bounds {
    face: u32,
    is_selected: bool,
    low: Vec3,
    high: Vec3,
}

impl<'a> Crossings<'a> {
    /// Looks for the faces that are close enough to go through each other. Hidden ones and those
    /// that share an edge do not.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `selection` - What is selected.
    pub fn new(mesh: &'a EditMesh, topology: &'a Topology, selection: &Selection) -> Self {
        let faces = 0..mesh.count(Domain::Face) as u32;
        let boxes = faces.filter(|face| !is_hidden(mesh, *face)).map(|face| {
            let corners = mesh.face(face);
            let points = corners.vertices().map(|vertex| mesh.position(vertex));
            Bounds {
                face,
                is_selected: selection.faces[face as usize],
                low: points.clone().fold(Vec3::INFINITY, Vec3::min),
                high: points.fold(Vec3::NEG_INFINITY, Vec3::max),
            }
        });
        let mut boxes: Vec<_> = boxes.collect();
        let mut pairs = Vec::new();
        find_pairs(&mut boxes, 0, &mut pairs);
        let are_apart = |[one, other]: &[u32; 2]| {
            let mut around = mesh.face(*one).edges().collect::<Vec<_>>().into_iter();
            !around.any(|edge| topology.edge_faces(edge).any(|face| face == *other))
        };
        pairs.retain(are_apart);
        pairs.sort_unstable();
        Self {
            faces: pairs.iter().flatten().copied().collect(),
            mesh,
            topology,
            pairs,
        }
    }

    /// Whether a face may go through another one.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    pub fn has(&self, face: u32) -> bool {
        self.faces.contains(&face)
    }

    /// Draws the lines where the faces go through each other, on both of them.
    ///
    /// # Arguments
    ///
    /// * `drawing` - A drawing on the same mesh.
    pub fn draw(&self, drawing: &mut Drawing) {
        for pair in &self.pairs {
            let faces = pair.map(|face| {
                let vertices: Vec<_> = self.mesh.face(face).vertices().collect();
                Plane::new(self.mesh, vertices)
            });
            for [start, end] in self.lines(*pair, &faces, drawing.near()) {
                for face in *pair {
                    let ends = [start, end].map(|place| drawing.on_face(face, place));
                    drawing.line(face, ends);
                }
            }
        }
    }

    /// The parts of a line that are in two faces, as their ends.
    ///
    /// # Arguments
    ///
    /// * `pair` - The faces.
    /// * `planes` - What is known of them.
    /// * `near` - How far from each other two points are the same.
    fn lines(&self, pair: [u32; 2], planes: &[Plane; 2], near: f32) -> Vec<[Vec3; 2]> {
        let [one, other] = planes;
        let along = one.normal.cross(other.normal);
        if along.length_squared() < PARALLEL {
            return Vec::new();
        }
        let mut points = Vec::new();
        for (face, plane) in [(pair[0], other), (pair[1], one)] {
            for corner in self.mesh.face(face).indices() {
                let ends = [corner, self.topology.next(corner)];
                let ends = ends.map(|it| self.mesh.position(self.mesh.corner_vertex(it)));
                points.extend(plane.meet(ends, near));
            }
        }
        points.sort_by(|a, b| a.dot(along).total_cmp(&b.dot(along)));
        points.dedup_by(|a, b| a.distance(*b) <= 2.0 * near);
        let lines = points.windows(2).map(|ends| [ends[0], ends[1]]);
        let is_inside = |[a, b]: &[Vec3; 2]| {
            let middle = a.midpoint(*b);
            planes.iter().all(|plane| plane.covers(middle, near))
        };
        lines.filter(is_inside).collect()
    }
}

/// Finds the boxes of selected faces that touch those of others. They are cut in two halves along
/// one axis after the other, and the ones that go across are looked at with both.
///
/// # Arguments
///
/// * `boxes` - The boxes, whose order changes.
/// * `depth` - How many times they were cut already.
/// * `pairs` - Where to add the faces.
fn find_pairs(boxes: &mut [Bounds], depth: usize, pairs: &mut Vec<[u32; 2]>) {
    const FEW: usize = 16;
    const DEEPEST: usize = 64;
    let has_both = boxes.iter().any(|it| it.is_selected) && boxes.iter().any(|it| !it.is_selected);
    if !has_both {
        return;
    }
    let axis = depth % 3;
    let middle = |it: &Bounds| it.low[axis] + it.high[axis];
    let half = boxes.len() / 2;
    if boxes.len() <= FEW || depth >= DEEPEST {
        for (index, one) in boxes.iter().enumerate() {
            pairs.extend(
                boxes[index + 1..]
                    .iter()
                    .filter_map(|other| touching(one, other)),
            );
        }
        return;
    }
    boxes.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
    let (left, right) = boxes.split_at_mut(half);
    let highest = left
        .iter()
        .map(|it| it.high[axis])
        .fold(f32::NEG_INFINITY, f32::max);
    let lowest = right
        .iter()
        .map(|it| it.low[axis])
        .fold(f32::INFINITY, f32::min);
    let near_left: Vec<_> = left.iter().filter(|it| it.high[axis] >= lowest).collect();
    let mut near_right: Vec<_> = right.iter().filter(|it| it.low[axis] <= highest).collect();
    let other_axis = (axis + 1) % 3;
    near_right.sort_by(|a, b| a.low[other_axis].total_cmp(&b.low[other_axis]));
    for one in near_left {
        let end = near_right.partition_point(|it| it.low[other_axis] <= one.high[other_axis]);
        pairs.extend(
            near_right[..end]
                .iter()
                .filter_map(|other| touching(one, other)),
        );
    }
    find_pairs(left, depth + 1, pairs);
    find_pairs(right, depth + 1, pairs);
}

/// The faces of two boxes that touch, the selected one first. `None` if they do not, or if both or
/// none of them is selected.
///
/// # Arguments
///
/// * `one` - A box.
/// * `other` - Another one.
fn touching(one: &Bounds, other: &Bounds) -> Option<[u32; 2]> {
    let is_close = one.low.cmple(other.high).all() && other.low.cmple(one.high).all();
    let faces = match one.is_selected {
        true => [one.face, other.face],
        false => [other.face, one.face],
    };
    (is_close && one.is_selected != other.is_selected).then_some(faces)
}

/// A flat face in space.
struct Plane {
    flat: FlatFace,
    normal: Vec3,
    origin: Vec3,
}

impl Plane {
    /// Reads a face.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `vertices` - The vertices around the face.
    fn new(mesh: &EditMesh, vertices: Vec<u32>) -> Self {
        let points: Vec<_> = vertices.iter().map(|it| mesh.position(*it)).collect();
        let normal = edit_mesh_types::newell_normal(points.iter().copied());
        Self {
            flat: FlatFace::new(&points),
            normal: normal.normalize_or_zero(),
            origin: points[0],
        }
    }

    /// Where a line meets the plane of the face. Both ends if it goes along.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the line.
    /// * `near` - How far from the plane a point is on it.
    fn meet(&self, ends: [Vec3; 2], near: f32) -> Vec<Vec3> {
        let away = ends.map(|end| (end - self.origin).dot(self.normal));
        let is_on = away.map(|away| away.abs() <= near);
        if is_on.contains(&true) {
            let ends = ends.into_iter().zip(is_on);
            return ends
                .filter_map(|(end, is_on)| is_on.then_some(end))
                .collect();
        }
        let part = away[0] / (away[0] - away[1]);
        let crosses = away[0] * away[1] < 0.0;
        crosses
            .then(|| ends[0].lerp(ends[1], part))
            .into_iter()
            .collect()
    }

    /// Whether a point of the plane is in the face or on its border.
    ///
    /// # Arguments
    ///
    /// * `place` - The point.
    /// * `near` - How far from the border a point is on it.
    fn covers(&self, place: Vec3, near: f32) -> bool {
        let place = self.flat.flatten(place);
        self.flat.contains(place) || self.flat.to_border(place) <= near
    }
}
