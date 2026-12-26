//! Cuts faces along lines that the user draws in a view.

mod finder;
mod sight;

use crate::common::with_selection;
use crate::drawing::Drawing;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
use finder::Finder;
use glam::{Vec2, Vec3};
use mesh_tools_types::{MeshRays, Selection};
use modeling_types::{Operation, OperationError};
use sight::{Segment, Sight};

/// Cuts the faces that are seen behind lines. The parts of a line that stop inside of a face cut
/// nothing.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.knife")]
pub struct Knife {
    /// What to cut along, as the user sees it: how far the points are does not matter.
    pub lines: Vec<KnifeLine>,
    /// Where the user looks from, in the mesh. Without it, they look along `direction` everywhere.
    pub eye: Option<Vec3>,
    /// Where the user looks, without `eye`.
    pub direction: Vec3,
    /// Cuts what is behind the first surface too.
    pub cuts_through: bool,
    /// Only cuts the selected faces.
    pub only_selected: bool,
    /// Selects the faces that the lines go around, instead of the cuts. A line that turns the other way
    /// inside of another one makes a hole.
    pub selects_inside: bool,
}

/// A line that goes from point to point.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct KnifeLine {
    /// The points, in the mesh. The first one is also the last if the line is closed.
    pub points: Vec<Vec3>,
}

impl Default for Knife {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            eye: None,
            direction: Vec3::NEG_Z,
            cuts_through: false,
            only_selected: false,
            selects_inside: false,
        }
    }
}

impl Operation for Knife {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let sight = self.sight()?;
        let topology = Topology::new(mesh);
        let mut cutter = Cutter {
            mesh,
            sight,
            faces: Finder::new(
                self.faces(mesh)
                    .map(|face| (face, seen_box(mesh, sight, face))),
            ),
            rays: (!self.cuts_through).then(|| MeshRays::new(mesh)),
            drawing: Drawing::new(mesh, &topology),
        };
        let mut last = None;
        for ends in self.lines.iter().flat_map(|line| line.points.windows(2)) {
            if last != Some(ends) {
                cutter.cut([ends[0], ends[1]]);
            }
            last = Some(ends);
        }
        let drawn = cutter.drawing.finish();
        let is_cut = !drawn.lines.is_empty();
        let result = match self.selects_inside {
            true => self.with_inside(drawn.mesh, sight),
            false => drawn.with_lines(),
        };
        match is_cut || (self.selects_inside && !Selection::of(&result).is_empty()) {
            true => Ok(result),
            false => Err(OperationError::new("the lines cross no face")),
        }
    }
}

impl Knife {
    /// How the user sees the mesh.
    ///
    /// # Errors
    ///
    /// Fails if there is no line, or if a setting is not possible.
    fn sight(&self) -> Result<Sight, OperationError> {
        let points = self.lines.iter().flat_map(|line| &line.points);
        let (sum, count) = points.fold((Vec3::ZERO, 0.0), |(sum, count), it| {
            (sum + it, count + 1.0)
        });
        if count == 0.0 {
            return Err(OperationError::new("there is no line to cut along"));
        }
        if !sum.is_finite() {
            return Err(OperationError::new("a point is not a number"));
        }
        let direction = self.eye.map_or(self.direction, |eye| sum / count - eye);
        let sight = Sight::new(self.eye, direction);
        sight.ok_or_else(|| OperationError::new("there is no direction to look to"))
    }

    /// The faces that can be cut.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    fn faces(&self, mesh: &EditMesh) -> impl Iterator<Item = u32> {
        let selected = self.only_selected.then(|| Selection::of(mesh).faces);
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        (0..mesh.count(Domain::Face) as u32).filter(move |face| {
            let is_hidden = hidden.is_some_and(|hidden| hidden[*face as usize]);
            !is_hidden && selected.as_ref().is_none_or(|it| it[*face as usize])
        })
    }

    /// The mesh with the faces inside of the lines selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `sight` - How the user sees it.
    fn with_inside(&self, mesh: EditMesh, sight: Sight) -> EditMesh {
        let sides = self.lines.iter().flat_map(|line| line.points.windows(2));
        let sides = sides.filter_map(|ends| Some([sight.seen(ends[0])?, sight.seen(ends[1])?]));
        let sides: Vec<_> = sides.collect();
        let rays = (!self.cuts_through).then(|| MeshRays::new(&mesh));
        let selection = Selection::of_faces(&mesh, |face| {
            let center = inner_point(&mesh, face);
            let is_inside = sight
                .seen(center)
                .is_some_and(|seen| goes_around(&sides, seen));
            is_inside
                && rays
                    .as_ref()
                    .is_none_or(|rays| sight.sees(rays, face, center))
        });
        with_selection(mesh, &selection)
    }
}

/// A point that is always inside of a face, even if it is hollow: the middle of its largest triangle.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
fn inner_point(mesh: &EditMesh, face: u32) -> Vec3 {
    let area = |[a, b, c]: &[Vec3; 3]| (b - a).cross(c - a).length_squared();
    let largest = triangles_of(mesh, face)
        .into_iter()
        .max_by(|a, b| area(a).total_cmp(&area(b)));
    largest.map_or(mesh.face_center(face), |points| {
        points.iter().sum::<Vec3>() / 3.0
    })
}

/// The triangles that a face is made of.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
fn triangles_of(mesh: &EditMesh, face: u32) -> Vec<[Vec3; 3]> {
    let corners = mesh.face(face);
    let points: Vec<_> = corners.vertices().map(|it| mesh.position(it)).collect();
    let triangles = mesh.face_triangles(face).into_iter();
    triangles
        .map(|it| it.map(|corner| points[corner]))
        .collect()
}

/// Whether lines go around a point: more often one way than the other.
///
/// # Arguments
///
/// * `sides` - The ends of the lines, which close something together.
/// * `point` - The point.
fn goes_around(sides: &[[Vec2; 2]], point: Vec2) -> bool {
    let turns = sides.iter().map(|[a, b]| {
        let is_between = (a.y > point.y) != (b.y > point.y);
        let is_crossed = is_between && point.x < a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x);
        match (is_crossed, b.y > a.y) {
            (true, true) => 1,
            (true, false) => -1,
            (false, _) => 0,
        }
    });
    turns.sum::<i32>() != 0
}

/// The box around a face in the image. `None` if a part of it is behind the eye.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `sight` - How the user sees it.
/// * `face` - The face.
fn seen_box(mesh: &EditMesh, sight: Sight, face: u32) -> Option<[Vec2; 2]> {
    let corners = mesh.face(face);
    let mut points = corners.vertices().map(|it| sight.seen(mesh.position(it)));
    let start = Some([Vec2::INFINITY, Vec2::NEG_INFINITY]);
    points.try_fold(start?, |[low, high], point| {
        let point = point?;
        Some([low.min(point), high.max(point)])
    })
}

/// What draws the cuts on the faces.
struct Cutter<'a> {
    mesh: &'a EditMesh,
    sight: Sight,
    faces: Finder,
    /// Finds what hides the rest. `None` to cut everything.
    rays: Option<MeshRays>,
    drawing: Drawing<'a>,
}

/// Where a face meets the plane that goes through the eye and a line.
#[derive(Clone, Copy)]
struct Meeting {
    place: Vec3,
    edge: u32,
    /// Where it is on this edge, from 0 to 1.
    part: f32,
}

impl Cutter<'_> {
    /// Draws a line on all the faces that are seen behind it.
    ///
    /// # Arguments
    ///
    /// * `ends` - The ends of the line, in the mesh.
    fn cut(&mut self, ends: [Vec3; 2]) {
        let Some(segment) = self.sight.segment(ends) else {
            return;
        };
        let [Some(from), Some(to)] = ends.map(|end| self.sight.seen(end)) else {
            return;
        };
        for face in self.faces.near([from, to]) {
            for pair in self.meetings(face, &segment).windows(2) {
                self.draw(face, &segment, [pair[0], pair[1]]);
            }
        }
    }

    /// Where the sides of a face meet the plane of a line, from one end of the face to the other.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `segment` - The line.
    fn meetings(&self, face: u32, segment: &Segment) -> Vec<Meeting> {
        let near = self.drawing.near();
        let away = |vertex: u32| {
            let away = segment.away(self.mesh.position(vertex));
            if away.abs() <= near { 0.0 } else { away }
        };
        let corners = self.mesh.face(face);
        let is_beside = |sign: f32| corners.vertices().any(|vertex| away(vertex) * sign > 0.0);
        if !is_beside(1.0) || !is_beside(-1.0) {
            return Vec::new();
        }
        let meetings = corners.edges().flat_map(|edge| {
            let ends = self.mesh.edges()[edge as usize];
            let [a, b] = ends.map(away);
            let first = (a == 0.0).then_some(0.0);
            let last = (b == 0.0).then_some(1.0);
            let between = (a * b < 0.0).then(|| a / (a - b));
            let [a, b] = ends.map(|end| self.mesh.position(end));
            let parts = [first, between, last].into_iter().flatten();
            parts.map(move |part| Meeting {
                place: a.lerp(b, part),
                edge,
                part,
            })
        });
        let mut meetings: Vec<_> = meetings.collect();
        let along = segment.normal.cross(self.mesh.face_normal(face));
        let far = |meeting: &Meeting| meeting.place.dot(along);
        meetings.sort_by(|a, b| far(a).total_cmp(&far(b)));
        meetings.dedup_by(|a, b| a.place.distance(b.place) <= near);
        meetings
    }

    /// Draws the part of a line that is between two sides of a face, if it is seen.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `segment` - The line.
    /// * `sides` - Where it meets the sides.
    fn draw(&mut self, face: u32, segment: &Segment, sides: [Meeting; 2]) {
        let [from, to] = sides.map(|side| side.place);
        let Some([start, end]) = segment.part_of([from, to]) else {
            return;
        };
        let [first, last] = [start, end].map(|stop| from.lerp(to, stop.part));
        if !self.is_seen(face, [first, last]) {
            return;
        }
        let stops = [(start, first, sides[0]), (end, last, sides[1])];
        let drawn = stops.map(|(stop, place, side)| match stop.at {
            None => self.drawing.on_edge(side.edge, side.part),
            Some(point) => {
                let found = self.sight.on_face(point, &triangles_of(self.mesh, face));
                self.drawing.on_face(face, found.unwrap_or(place))
            }
        });
        if drawn[0] != drawn[1] {
            self.drawing.line(face, drawn);
        }
    }

    /// Whether the user sees a line of a face, or a part of it.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `ends` - The ends of the line.
    fn is_seen(&self, face: u32, ends: [Vec3; 2]) -> bool {
        let Some(rays) = &self.rays else {
            return true;
        };
        let [from, to] = ends;
        let mut places = [0.5, 0.1, 0.9, 0.3, 0.7]
            .map(|part| from.lerp(to, part))
            .into_iter();
        places.any(|place| self.sight.sees(rays, face, place))
    }
}
