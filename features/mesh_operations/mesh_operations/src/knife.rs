//! Cuts faces along lines that the user draws in a view.

mod sight;

use crate::common::with_selection;
use crate::drawing::Drawing;
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use engine_api::ecs::Component;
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
    /// Selects the faces that are seen inside of what the lines close together, instead of the cuts.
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
        let mut points = self.lines.iter().flat_map(|line| &line.points);
        if !points.all(|point| point.is_finite()) {
            return Err(OperationError::new("a point is not a number"));
        }
        let points = self.lines.iter().flat_map(|line| &line.points);
        let (sum, count) = points.fold((Vec3::ZERO, 0.0), |(sum, count), it| {
            (sum + it, count + 1.0)
        });
        let direction = match self.eye {
            Some(eye) => sum / f32::max(count, 1.0) - eye,
            None => self.direction,
        };
        let sight = Sight::new(self.eye, direction);
        let sight = sight.ok_or_else(|| OperationError::new("there is no direction to look to"))?;
        let topology = Topology::new(mesh);
        let selection = Selection::of(mesh);
        let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
        let takes = |face: &u32| {
            let face = *face as usize;
            let is_hidden = hidden.is_some_and(|hidden| hidden[face]);
            !is_hidden && (!self.only_selected || selection.faces[face])
        };
        let faces = (0..mesh.count(Domain::Face) as u32).filter(takes);
        let mut cutter = Cutter {
            mesh,
            sight,
            faces: faces.collect(),
            rays: (!self.cuts_through).then(|| MeshRays::new(mesh)),
            drawing: Drawing::new(mesh, &topology),
        };
        for ends in self.lines.iter().flat_map(|line| line.points.windows(2)) {
            cutter.cut([ends[0], ends[1]]);
        }
        let drawn = cutter.drawing.finish();
        match (self.selects_inside, drawn.lines.is_empty()) {
            (true, _) => Ok(self.with_inside(drawn.mesh, sight)),
            (false, true) => Err(OperationError::new("the lines cross no face")),
            (false, false) => Ok(drawn.with_lines()),
        }
    }
}

impl Knife {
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
                .is_some_and(|seen| go_around(&sides, seen));
            is_inside && rays.as_ref().is_none_or(|rays| sight.sees(rays, center))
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
    let corners = mesh.face(face);
    let points: Vec<_> = corners.vertices().map(|it| mesh.position(it)).collect();
    let triangles = mesh.face_triangles(face).into_iter();
    let triangles = triangles.map(|corners| corners.map(|corner| points[corner]));
    let area = |[a, b, c]: &[Vec3; 3]| (b - a).cross(c - a).length_squared();
    let largest = triangles.max_by(|a, b| area(a).total_cmp(&area(b)));
    largest.map_or(points[0], |points| points.iter().sum::<Vec3>() / 3.0)
}

/// Whether lines go around a point an odd number of times.
///
/// # Arguments
///
/// * `sides` - The ends of the lines, which close something together.
/// * `point` - The point.
fn go_around(sides: &[[Vec2; 2]], point: Vec2) -> bool {
    let crossed = sides.iter().filter(|[a, b]| {
        let is_between = (a.y > point.y) != (b.y > point.y);
        is_between && point.x < a.x + (point.y - a.y) / (b.y - a.y) * (b.x - a.x)
    });
    crossed.count() % 2 == 1
}

/// What draws the cuts on the faces.
struct Cutter<'a> {
    mesh: &'a EditMesh,
    sight: Sight,
    faces: Vec<u32>,
    /// Finds what hides the rest. `None` to cut everything.
    rays: Option<MeshRays>,
    drawing: Drawing<'a>,
}

/// Where a face meets the plane that goes through the eye and a line.
#[derive(Clone, Copy)]
struct Meeting {
    /// How far along the line it is seen: 0 is its start, and 1 its end.
    along: f32,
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
        for index in 0..self.faces.len() {
            let face = self.faces[index];
            let meetings = self.meetings(face, &segment);
            for pair in meetings.windows(2) {
                self.draw(face, &segment, [pair[0], pair[1]]);
            }
        }
    }

    /// Where the sides of a face meet the plane of a line, in the order of the line.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `segment` - The line.
    fn meetings(&self, face: u32, segment: &Segment) -> Vec<Meeting> {
        let corners = self.mesh.face(face);
        let near = self.drawing.near();
        let away = |vertex: u32| {
            let away = segment.away(self.mesh.position(vertex));
            if away.abs() <= near { 0.0 } else { away }
        };
        let sides = corners.vertices().map(away);
        let (low, high) = sides.fold((0.0, 0.0), |(low, high), it| {
            (f32::min(low, it), f32::max(high, it))
        });
        if low == 0.0 || high == 0.0 {
            return Vec::new();
        }
        let meetings = corners.edges().flat_map(|edge| {
            let ends = self.mesh.edges()[edge as usize];
            let [a, b] = ends.map(away);
            let parts = match (a == 0.0, b == 0.0) {
                (false, false) if a * b < 0.0 => vec![a / (a - b)],
                (false, false) => Vec::new(),
                (true, false) => vec![0.0],
                (false, true) => vec![1.0],
                (true, true) => vec![0.0, 1.0],
            };
            let [a, b] = ends.map(|end| self.mesh.position(end));
            let meetings = parts
                .into_iter()
                .map(move |part| (edge, part, a.lerp(b, part)));
            meetings.collect::<Vec<_>>()
        });
        let meetings = meetings.filter_map(|(edge, part, place)| {
            let along = segment.along(place)?;
            Some(Meeting {
                along,
                place,
                edge,
                part,
            })
        });
        let mut meetings: Vec<_> = meetings.collect();
        meetings.sort_by(|a, b| a.along.total_cmp(&b.along));
        meetings.dedup_by(|a, b| a.place.distance(b.place) <= near);
        meetings
    }

    /// Draws the part of a line that is between two sides of a face, if it is seen.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    /// * `segment` - The line.
    /// * `sides` - Where it meets the sides, in the order of the line.
    fn draw(&mut self, face: u32, segment: &Segment, sides: [Meeting; 2]) {
        let [from, to] = sides;
        if from.along >= 1.0 || to.along <= 0.0 {
            return;
        }
        let normal = self.mesh.face_normal(face);
        let inside = |along: f32| segment.on_plane(along, from.place, normal);
        let start = (from.along < 0.0).then(|| inside(0.0));
        let end = (to.along > 1.0).then(|| inside(1.0));
        let (Some(first), Some(last)) = (
            start.unwrap_or(Some(from.place)),
            end.unwrap_or(Some(to.place)),
        ) else {
            return;
        };
        let middle = first.midpoint(last);
        if self
            .rays
            .as_ref()
            .is_some_and(|rays| !self.sight.sees(rays, middle))
        {
            return;
        }
        let ends =
            [(start, first, from), (end, last, to)].map(|(inside, place, side)| match inside {
                Some(_) => self.drawing.on_face(face, place),
                None => self.drawing.on_edge(side.edge, side.part),
            });
        if ends[0] != ends[1] {
            self.drawing.line(face, ends);
        }
    }
}
