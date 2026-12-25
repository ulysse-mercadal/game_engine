use crate::common::is_hidden;
use edit_mesh_types::{Domain, EditMesh, Topology, newell_normal};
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
}

/// The box around a face.
#[derive(Clone, Copy)]
struct Bounds {
    face: u32,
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
                low: points.clone().fold(Vec3::INFINITY, Vec3::min),
                high: points.fold(Vec3::NEG_INFINITY, Vec3::max),
            }
        });
        let is_selected = |it: &Bounds| selection.faces[it.face as usize];
        let (some, others) = boxes.partition(is_selected);
        let mut pairs = Vec::new();
        find_pairs(some, others, &mut pairs);
        let are_apart = |[one, other]: &[u32; 2]| {
            let mut around = mesh.face(*one).edges().collect::<Vec<_>>().into_iter();
            !around.any(|edge| topology.edge_faces(edge).any(|face| face == *other))
        };
        pairs.retain(are_apart);
        pairs.sort_unstable();
        Self {
            mesh,
            topology,
            pairs,
        }
    }

    /// The faces that may go through another one.
    pub fn faces(&self) -> HashSet<u32> {
        self.pairs.iter().flatten().copied().collect()
    }

    /// Only keeps some of the faces.
    ///
    /// # Arguments
    ///
    /// * `keeps` - Tells whether to keep each one.
    pub fn retain(&mut self, keeps: impl Fn(u32) -> bool) {
        self.pairs
            .retain(|pair| pair.iter().all(|face| keeps(*face)));
    }

    /// The lines where the faces go through each other, with both faces.
    ///
    /// # Arguments
    ///
    /// * `near` - How far from each other two points are the same.
    pub fn found(&self, near: f32) -> Vec<([u32; 2], [Vec3; 2])> {
        let lines = self.pairs.iter().flat_map(|pair| {
            let planes = pair.map(|face| {
                let vertices: Vec<_> = self.mesh.face(face).vertices().collect();
                Plane::new(self.mesh, vertices)
            });
            let lines = self.lines(*pair, &planes, near).into_iter();
            lines.map(|line| (*pair, line))
        });
        lines.collect()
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

/// Finds the boxes of a list that touch those of another one. The longest list is cut in two halves
/// until there are few boxes left.
///
/// # Arguments
///
/// * `some` - The boxes of selected faces.
/// * `others` - Those of the others.
/// * `pairs` - Where to add the faces.
fn find_pairs(mut some: Vec<Bounds>, mut others: Vec<Bounds>, pairs: &mut Vec<[u32; 2]>) {
    const FEW: usize = 256;
    let [Some(around_some), Some(around_others)] = [&some, &others].map(|it| around(it)) else {
        return;
    };
    some.retain(|it| it.touches(&around_others));
    others.retain(|it| it.touches(&around_some));
    if some.len() * others.len() <= FEW {
        for one in &some {
            let near = others.iter().filter(|other| one.touches(other));
            pairs.extend(near.map(|other| [one.face, other.face]));
        }
        return;
    }
    if some.len() >= others.len() {
        let half = second_half(&mut some);
        find_pairs(some, others.clone(), pairs);
        find_pairs(half, others, pairs);
    } else {
        let half = second_half(&mut others);
        find_pairs(some.clone(), others, pairs);
        find_pairs(some, half, pairs);
    }
}

/// Takes away the half of some boxes that is the farthest along the axis where they are the most
/// spread.
///
/// # Arguments
///
/// * `boxes` - The boxes, at least two.
fn second_half(boxes: &mut Vec<Bounds>) -> Vec<Bounds> {
    let middles = || boxes.iter().map(|it| it.low + it.high);
    let low = middles().fold(Vec3::INFINITY, Vec3::min);
    let high = middles().fold(Vec3::NEG_INFINITY, Vec3::max);
    let axis = (high - low).max_position();
    let middle = |it: &Bounds| it.low[axis] + it.high[axis];
    let half = boxes.len() / 2;
    boxes.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
    boxes.split_off(half)
}

/// The box around several boxes. `None` if there is none.
///
/// # Arguments
///
/// * `boxes` - The boxes.
fn around(boxes: &[Bounds]) -> Option<Bounds> {
    let all = boxes.iter().copied();
    all.reduce(|all, it| Bounds {
        low: all.low.min(it.low),
        high: all.high.max(it.high),
        ..all
    })
}

impl Bounds {
    /// Whether two boxes touch.
    ///
    /// # Arguments
    ///
    /// * `other` - The other box.
    fn touches(&self, other: &Self) -> bool {
        self.low.cmple(other.high).all() && other.low.cmple(self.high).all()
    }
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
        let normal = newell_normal(points.iter().copied());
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
