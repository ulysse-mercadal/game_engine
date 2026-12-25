use super::chain::{Chain, chains};
use super::curve::Curve;
use super::moved;
use crate::common::selected;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::{Operation, OperationError};

const MOST_TIMES: u32 = 100;

/// Leaves the same distance between the vertices of each selected line of edges. They stay on the
/// line.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.space_loops")]
pub struct SpaceLoops {
    /// Goes through the vertices with a round line instead of a straight one.
    pub is_round: bool,
    /// How far vertices go towards their new place, from 0 to 1.
    pub strength: f32,
}

impl Default for SpaceLoops {
    fn default() -> Self {
        Self {
            is_round: true,
            strength: 1.0,
        }
    }
}

impl Operation for SpaceLoops {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let places = selected_lines(mesh)?.into_iter().flat_map(|line| {
            let places = spaced(points(mesh, &line.vertices), line.is_closed, self.is_round);
            line.vertices.into_iter().zip(places)
        });
        moved(mesh, places, self.strength)
    }
}

/// The points of a line, once there is the same distance between them.
///
/// # Arguments
///
/// * `points` - The points, in order.
/// * `is_closed` - Whether the line comes back to the first point. It can then move too.
/// * `is_round` - Whether the line turns little by little, instead of at the points.
fn spaced(points: Vec<Vec3>, is_closed: bool, is_round: bool) -> Vec<Vec3> {
    let count = points.len();
    let curve = Curve::new(points, is_closed, is_round).measured();
    let step = curve.length() / (count - usize::from(!is_closed)).max(1) as f32;
    let start = match is_closed {
        true => {
            let starts = 0..count;
            let starts = starts.map(|index| curve.distance_to(index) - step * index as f32);
            starts.sum::<f32>() / count as f32
        }
        false => 0.0,
    };
    let places = (0..count).map(|index| curve.at(start + step * index as f32));
    places.collect()
}

/// Makes each selected line of edges turn more evenly, without shrinking it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.relax_loops")]
pub struct RelaxLoops {
    /// How many times.
    pub repeat: u32,
    /// Compares each vertex with a round line through the others instead of a straight one.
    pub is_round: bool,
    /// Also leaves the same distance between the vertices.
    pub is_even: bool,
}

impl Default for RelaxLoops {
    fn default() -> Self {
        Self {
            repeat: 1,
            is_round: true,
            is_even: true,
        }
    }
}

impl Operation for RelaxLoops {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let places = selected_lines(mesh)?.into_iter().flat_map(|line| {
            let mut points = points(mesh, &line.vertices);
            for _ in 0..self.repeat.min(MOST_TIMES) {
                let old = points;
                points = relaxed(&old, line.is_closed, self.is_round);
                if line.is_closed {
                    resize(&mut points, &old);
                }
                if self.is_even {
                    points = spaced(points, line.is_closed, self.is_round);
                }
            }
            line.vertices.into_iter().zip(points)
        });
        moved(mesh, places, 1.0)
    }
}

/// Gives back their size to points around something: as far from their middle as before.
///
/// # Arguments
///
/// * `points` - The points to change.
/// * `old` - Where they were.
fn resize(points: &mut [Vec3], old: &[Vec3]) {
    let middle = |points: &[Vec3]| points.iter().sum::<Vec3>() / points.len() as f32;
    let center = middle(points);
    let size = |points: &[Vec3], center| {
        let distances = points.iter().map(|point| point.distance(center));
        distances.sum::<f32>()
    };
    let scale = size(old, middle(old)) / size(points, center);
    if scale.is_finite() {
        for point in points {
            *point = center + (*point - center) * scale;
        }
    }
}

/// The points of a line, each one halfway to where a line through its neighbors goes. The ends of an
/// open line stay.
///
/// # Arguments
///
/// * `points` - The points, in order.
/// * `is_closed` - Whether the line comes back to the first point.
/// * `is_round` - Whether the line through the neighbors turns little by little.
fn relaxed(points: &[Vec3], is_closed: bool, is_round: bool) -> Vec<Vec3> {
    let count = points.len() as isize;
    let near = |index: isize| match is_closed {
        true => Some(points[index.rem_euclid(count) as usize]),
        false => points.get(usize::try_from(index).ok()?).copied(),
    };
    let new = (0..count).map(|index| {
        let place = points[index as usize];
        let [Some(before), Some(after)] = [near(index - 1), near(index + 1)] else {
            return place;
        };
        let around = [near(index - 3), Some(before), Some(after), near(index + 3)];
        let start = usize::from(around[0].is_some());
        let line = Curve::new(around.into_iter().flatten().collect(), false, is_round);
        let [from, to] = [start, start + 1].map(|point| line.distance_to(point));
        let share = before.distance(place) / (before.distance(place) + place.distance(after));
        let share = if share.is_finite() { share } else { 0.5 };
        place.midpoint(line.at(from + (to - from) * share))
    });
    new.collect()
}

/// Bends the lines of edges that go through the selection, so that they turn little by little from
/// one selected vertex to the next one. The selected vertices do not move.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.curve_loops")]
pub struct CurveLoops {
    /// Leaves the same distance between the vertices from a selected one to the next.
    pub is_even: bool,
    /// How far vertices go towards the curve, from 0 to 1.
    pub strength: f32,
}

impl Default for CurveLoops {
    fn default() -> Self {
        Self {
            is_even: true,
            strength: 1.0,
        }
    }
}

impl Operation for CurveLoops {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let hidden = mesh.values::<bool>(Domain::Edge, names::HIDDEN);
        let hidden = hidden.unwrap_or_default();
        let is_seen = |edge: u32| hidden.get(edge as usize) != Some(&true);
        let lines = chains(mesh, &topology, is_seen).into_iter();
        let lines = lines.flat_map(|line| line.cut(|around| is_corner(mesh, &topology, around)));
        let places = lines.flat_map(|line| self.curved(mesh, &selection, line));
        let places: Vec<_> = places.collect();
        match places.is_empty() {
            false => moved(mesh, places, self.strength),
            true => Err(OperationError::new(
                "select several vertices of the same line of edges, with others between them",
            )),
        }
    }
}

impl CurveLoops {
    /// Where the vertices between the selected ones of a line go.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `selection` - What is selected.
    /// * `line` - The line.
    fn curved(&self, mesh: &EditMesh, selection: &Selection, line: Chain) -> Vec<(u32, Vec3)> {
        let is_known = |vertex: &u32| selection.vertices[*vertex as usize];
        if line.vertices.iter().filter(|it| is_known(it)).count() < 2 {
            return Vec::new();
        }
        let line = opened(line, is_known);
        let places = points(mesh, &line.vertices);
        let known = (0..).zip(&line.vertices);
        let known = known.filter(|(_, vertex)| is_known(vertex));
        let known = known.map(|(index, _)| index).collect();
        let through = Through::new(&places, known, line.is_closed);
        let old = Curve::new(places, line.is_closed, false);
        let share = |start: usize, index: usize, end: usize| match self.is_even {
            true => (index - start) as f32 / (end - start) as f32,
            false => old.share(start, index, end),
        };
        let mut found = Vec::new();
        for (part, ends) in through.known.windows(2).enumerate() {
            let between = (0..).zip(&line.vertices);
            let between = between.take(ends[1]).skip(ends[0] + 1);
            found.extend(between.map(|(index, vertex)| {
                let place = through.at(part, share(ends[0], index, ends[1]));
                (*vertex, place)
            }));
        }
        found
    }
}

/// Whether the border of the mesh turns sharply at a vertex.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `around` - The vertex before it on the border, itself and the one after.
fn is_corner(mesh: &EditMesh, topology: &Topology, around: [u32; 3]) -> bool {
    let [before, place, after] = around.map(|vertex| mesh.position(vertex));
    let sides = [place - before, after - place].map(Vec3::normalize_or_zero);
    topology.vertex_faces(around[1]).count() == 1 && sides[0].dot(sides[1]) < 0.5
}

/// A closed line without its largest part that has nothing that is known, if this is most of it.
/// Otherwise it stays closed, and starts at a vertex that is known.
///
/// # Arguments
///
/// * `line` - The line. An open one stays as it is.
/// * `is_known` - Tells whether a vertex does not move. Several ones do not.
fn opened(mut line: Chain, is_known: impl Fn(&u32) -> bool) -> Chain {
    if !line.is_closed {
        return line;
    }
    let count = line.vertices.len();
    let known = (0..count).filter(|index| is_known(&line.vertices[*index]));
    let known: Vec<_> = known.collect();
    let nexts = known.iter().skip(1).copied().chain([known[0] + count]);
    let gaps = known.iter().zip(nexts).map(|(from, to)| (to - from, *from));
    let (gap, from) = gaps.max().unwrap_or_default();
    line.is_closed = gap * 2 <= count;
    let start = match line.is_closed {
        true => known[0],
        false => from + gap.div_ceil(2),
    };
    line.vertices.rotate_left(start % count);
    line
}

/// A round line through the vertices that do not move.
struct Through {
    /// Their places in the line of edges.
    known: Vec<usize>,
    curve: Curve,
    /// The number of the point of the curve that is the first of them.
    first: usize,
}

impl Through {
    /// Goes through some vertices of a line. An open curve also looks at the vertex before the first
    /// one and at the one after the last, to go on the same way.
    ///
    /// # Arguments
    ///
    /// * `places` - Where all the vertices of the line are.
    /// * `known` - The places in the line of those that do not move, at least two.
    /// * `is_closed` - Whether the line comes back to its first vertex, which then does not move.
    fn new(places: &[Vec3], mut known: Vec<usize>, is_closed: bool) -> Self {
        let [start, end] = [known[0], known[known.len() - 1]];
        let before = start.checked_sub(1).map(|index| places[index]);
        let after = places.get(end + 1).filter(|_| !is_closed).copied();
        let knots = known.iter().map(|index| places[*index]);
        let knots = before.into_iter().chain(knots).chain(after);
        let curve = Curve::new(knots.collect(), is_closed, true).measured();
        if is_closed {
            known.push(places.len());
        }
        Self {
            known,
            curve,
            first: usize::from(before.is_some()),
        }
    }

    /// A point of the curve between two vertices that do not move.
    ///
    /// # Arguments
    ///
    /// * `part` - The number of the first of both.
    /// * `share` - How far it is, from 0 to 1.
    fn at(&self, part: usize, share: f32) -> Vec3 {
        let start = self.first + part;
        let [from, to] = [start, start + 1].map(|knot| self.curve.distance_to(knot));
        self.curve.at(from + (to - from) * share)
    }
}

/// The selected edges, in lines.
///
/// # Arguments
///
/// * `mesh` - The mesh.
///
/// # Errors
///
/// Fails if no edge is selected.
fn selected_lines(mesh: &EditMesh) -> Result<Vec<Chain>, OperationError> {
    let selection = selected(mesh)?;
    let topology = Topology::new(mesh);
    let lines = chains(mesh, &topology, |edge| selection.edges[edge as usize]);
    match lines.is_empty() {
        true => Err(OperationError::new("no edge is selected")),
        false => Ok(lines),
    }
}

/// Where vertices are.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `vertices` - The vertices.
fn points(mesh: &EditMesh, vertices: &[u32]) -> Vec<Vec3> {
    let places = vertices.iter().map(|vertex| mesh.position(*vertex));
    places.collect()
}
