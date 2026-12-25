//! Links vertices by lines that cut the faces between them.

use crate::common::{is_hidden, selected};
use crate::drawing::{Drawing, Drawn};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{FlatFace, picks};
use modeling_types::{Operation, OperationError};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// Cuts the faces between the selected vertices, straight from one to the next in the order that
/// they were picked.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.connect_path")]
pub struct ConnectPath;

impl Operation for ConnectPath {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let vertices: Vec<_> = selected(mesh)?.elements(Domain::Vertex).collect();
        let picked = picks(mesh, Domain::Vertex);
        let order = match (picked.len() == vertices.len(), vertices.len()) {
            (_, ..2) => return Err(OperationError::new("select at least two vertices")),
            (true, _) => picked,
            (false, 2) => vertices,
            _ => return Err(OperationError::new("pick the vertices one after the other")),
        };
        let mut result = Drawn {
            mesh: mesh.clone(),
            lines: Default::default(),
        };
        for ends in order.windows(2) {
            let mut drawn = connect(&result.mesh, [ends[0], ends[1]])?;
            drawn.lines.extend(result.lines);
            result = drawn;
        }
        Ok(result.with_lines())
    }
}

/// Cuts the faces from one vertex to another.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `ends` - The two vertices.
///
/// # Errors
///
/// Fails if no line on the surface links them.
fn connect(mesh: &EditMesh, ends: [u32; 2]) -> Result<Drawn, OperationError> {
    let topology = Topology::new(mesh);
    let mut drawing = Drawing::new(mesh, &topology);
    let steps = Section::new(mesh, &topology, ends).way(ends);
    let steps =
        steps.ok_or_else(|| OperationError::new("no surface goes straight between them"))?;
    let mut lines = Vec::new();
    for step in steps {
        let [from, to] = [step.from, step.to].map(|point| match point {
            Point::Vertex(vertex) => vertex,
            Point::Edge(edge, part) => drawing.on_edge(edge, f32::from_bits(part)),
        });
        match step.face {
            Some(face) => drawing.line(face, [from, to]),
            None => lines.push([from.min(to), from.max(to)]),
        }
    }
    let mut drawn = drawing.finish();
    drawn.lines.extend(lines);
    Ok(drawn)
}

/// Where a plane meets the edges of a mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Point {
    Vertex(u32),
    /// An edge, with the bits of the place on it, from 0 to 1.
    Edge(u32, u32),
}

/// A part of a line.
struct Step {
    /// The face that it goes across. `None` for an edge.
    face: Option<u32>,
    from: Point,
    to: Point,
}

/// The line where a plane cuts a mesh.
struct Section<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    /// On which side of the plane each vertex is: 0 on it.
    sides: Vec<f32>,
    /// Of the plane.
    normal: Vec3,
}

impl<'a> Section<'a> {
    /// Cuts a mesh by the plane that goes through two vertices and along the direction that the
    /// surface looks to there.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `ends` - The vertices.
    fn new(mesh: &'a EditMesh, topology: &'a Topology, ends: [u32; 2]) -> Self {
        let [a, b] = ends.map(|end| mesh.position(end));
        let faces = ends.into_iter().flat_map(|end| topology.vertex_faces(end));
        let up: Vec3 = faces.map(|face| mesh.face_normal(face)).sum();
        let along = (b - a).normalize_or(Vec3::X);
        let normal = along.cross(up).normalize_or(along.any_orthonormal_vector());
        let near = a.distance(b) * 1e-5;
        let side = |place: &Vec3| {
            let side = (*place - a).dot(normal);
            if side.abs() <= near { 0.0 } else { side }
        };
        let mut sides: Vec<_> = mesh.positions().iter().map(side).collect();
        ends.iter().for_each(|end| sides[*end as usize] = 0.0);
        Self {
            mesh,
            topology,
            sides,
            normal,
        }
    }

    /// The shortest way from one vertex to another along the line.
    ///
    /// # Arguments
    ///
    /// * `ends` - The vertices.
    fn way(&self, ends: [u32; 2]) -> Option<Vec<Step>> {
        let [start, end] = ends.map(Point::Vertex);
        let mut known = BTreeMap::from([(start, (0.0_f32, start, None))]);
        let mut waiting = BinaryHeap::from([(Reverse(0_u32), Reverse(start))]);
        while let Some((_, Reverse(point))) = waiting.pop() {
            if point == end {
                break;
            }
            let length = known[&point].0;
            for (face, next) in self.after(point) {
                let length = length + self.place(point).distance(self.place(next));
                if known.get(&next).is_none_or(|known| length < known.0) {
                    known.insert(next, (length, point, face));
                    waiting.push((Reverse(length.to_bits()), Reverse(next)));
                }
            }
        }
        let mut steps = Vec::new();
        let mut to = end;
        while to != start {
            let (_, from, face) = *known.get(&to)?;
            steps.push(Step { face, from, to });
            to = from;
        }
        Some(steps)
    }

    /// The points that a straight line links to another one, each with the face that it goes across,
    /// or none along an edge.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    fn after(&self, point: Point) -> Vec<(Option<u32>, Point)> {
        let mut after = Vec::new();
        let faces: Vec<_> = match point {
            Point::Vertex(vertex) => {
                for edge in self.topology.vertex_edges(vertex) {
                    let ends = self.mesh.edges()[*edge as usize].into_iter();
                    let others =
                        ends.filter(|end| *end != vertex && self.sides[*end as usize] == 0.0);
                    after.extend(others.map(|end| (None, Point::Vertex(end))));
                }
                self.topology.vertex_faces(vertex).collect()
            }
            Point::Edge(edge, _) => self.topology.edge_faces(edge).collect(),
        };
        for face in faces
            .into_iter()
            .filter(|face| !is_hidden(self.mesh, *face))
        {
            let points = self.points(face);
            let vertices = self.mesh.face(face);
            let flat = vertices.vertices().map(|vertex| self.mesh.position(vertex));
            let flat = FlatFace::new(&flat.collect::<Vec<_>>());
            let is_linked = |ends: &&[Point]| {
                let middle = self.place(ends[0]).midpoint(self.place(ends[1]));
                ends.contains(&point) && flat.contains(flat.flatten(middle))
            };
            let others = points.windows(2).filter(is_linked).flatten();
            let others = others.filter(|other| **other != point);
            after.extend(others.map(|other| (Some(face), *other)));
        }
        after
    }

    /// Where the plane meets the border of a face, from one side to the other.
    ///
    /// # Arguments
    ///
    /// * `face` - The face.
    fn points(&self, face: u32) -> Vec<Point> {
        let along = self.normal.cross(self.mesh.face_normal(face));
        let face = self.mesh.face(face);
        let vertices = face.vertices();
        let vertices = vertices.filter(|vertex| self.sides[*vertex as usize] == 0.0);
        let edges = face.edges().filter_map(|edge| {
            let [a, b] = self.mesh.edges()[edge as usize].map(|end| self.sides[end as usize]);
            (a * b < 0.0).then(|| Point::Edge(edge, (a / (a - b)).to_bits()))
        });
        let mut points: Vec<_> = vertices.map(Point::Vertex).chain(edges).collect();
        let distance = |point: &Point| self.place(*point).dot(along);
        points.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
        points
    }

    /// Where a point is.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    fn place(&self, point: Point) -> Vec3 {
        match point {
            Point::Vertex(vertex) => self.mesh.position(vertex),
            Point::Edge(edge, part) => {
                let ends = self.mesh.edges()[edge as usize];
                let [a, b] = ends.map(|end| self.mesh.position(end));
                a.lerp(b, f32::from_bits(part))
            }
        }
    }
}
