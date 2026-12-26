use crate::common::selected;
use crate::drawing::Drawing;
use crate::into_face::into_face;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::{Gesture, Operation, OperationError};

/// How close to the ends of the edges a cut can be, as a part of them.
const CLOSEST: f32 = 0.001;

/// Cuts the faces beside the selected edges, on both sides.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.offset_loops")]
pub struct OffsetLoops {
    /// How far the cuts are, from 0, on the selected edges, to 1, on the next ones.
    pub slide: f32,
    /// Goes around the ends of open lines too.
    pub goes_around: bool,
}

impl Default for OffsetLoops {
    fn default() -> Self {
        Self {
            slide: 0.5,
            goes_around: false,
        }
    }
}

impl Operation for OffsetLoops {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let topology = Topology::new(mesh);
        let selection = Selection::of(mesh);
        let lengths = selection.elements(Domain::Vertex).flat_map(|vertex| {
            let edges = topology.vertex_edges(vertex).iter();
            let edges = edges.filter(|edge| !selection.edges[**edge as usize]);
            edges.map(|edge| {
                let [a, b] = mesh.edges()[*edge as usize].map(|end| mesh.position(end));
                a.distance(b)
            })
        });
        let (sum, count) = lengths.fold((0.0, 0.0), |(sum, count), it| (sum + it, count + 1.0));
        let mean = (sum / f32::max(count, 1.0)).max(f32::MIN_POSITIVE);
        let slide = gesture.typed.unwrap_or(gesture.moved.length() / mean);
        Self {
            slide: slide.clamp(CLOSEST, 1.0 - CLOSEST),
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        if !selection.edges.contains(&true) {
            return Err(OperationError::new("no edge is selected"));
        }
        let topology = Topology::new(mesh);
        let mut beside = Beside {
            mesh,
            topology: &topology,
            selection: &selection,
            drawing: Drawing::new(mesh, &topology),
            slide: self.slide.clamp(CLOSEST, 1.0 - CLOSEST),
        };
        for corner in 0..mesh.count(Domain::Corner) as u32 {
            beside.cut(corner, self.goes_around);
        }
        let drawn = beside.drawing.finish();
        match drawn.lines.is_empty() {
            true => Err(OperationError::new("there is no face to cut")),
            false => Ok(drawn.with_lines()),
        }
    }
}

/// What draws the lines beside the selected edges.
struct Beside<'a> {
    mesh: &'a EditMesh,
    topology: &'a Topology,
    selection: &'a Selection,
    drawing: Drawing<'a>,
    slide: f32,
}

impl Beside<'_> {
    /// Draws what is beside a corner: a line along the edge that it starts if it is selected, or one
    /// across the corner if the selected edges only touch it there.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    /// * `goes_around` - Whether to go around the ends of open lines.
    fn cut(&mut self, corner: u32, goes_around: bool) {
        let before = self.topology.previous(corner);
        let ends = match self.takes(corner) {
            true => {
                let next = self.topology.next(corner);
                [self.point(corner, before), self.point(next, next)]
            }
            false if self.takes(before) => return,
            false => {
                let edges = self.topology.vertex_edges(self.mesh.corner_vertex(corner));
                let taken = edges
                    .iter()
                    .filter(|it| self.selection.edges[**it as usize]);
                let taken = taken.count();
                if taken == 0 || (taken == 1 && !goes_around) {
                    return;
                }
                [self.point(corner, before), self.point(corner, corner)]
            }
        };
        let face = self.topology.corner_face(corner);
        self.drawing.line(face, ends);
    }

    /// Whether the edge that a corner starts is selected.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner.
    fn takes(&self, corner: u32) -> bool {
        self.selection.edges[self.mesh.corner_edge(corner) as usize]
    }

    /// The point where a line passes beside a vertex, on an edge that leaves it. If this edge is
    /// selected too, the point is inside of the face.
    ///
    /// # Arguments
    ///
    /// * `corner` - The corner of the vertex.
    /// * `side` - The corner that starts the edge.
    fn point(&mut self, corner: u32, side: u32) -> u32 {
        let vertex = self.mesh.corner_vertex(corner);
        let edge = self.mesh.corner_edge(side);
        if self.takes(side) {
            let own = self.mesh.position(vertex);
            let into = into_face(self.mesh, self.topology, corner);
            let is_shared = into.is_some_and(|into| {
                let mut ends = into.end.iter().filter(|(_, much)| *much > 0.0);
                ends.all(|(end, _)| self.is_on_line(self.mesh.corner_vertex(*end)))
            });
            let way = into.map_or(Vec3::ZERO, |into| into.way);
            let part = self.part(is_shared);
            let face = self.topology.corner_face(corner);
            return self.drawing.on_face(face, own + way * part);
        }
        let ends = self.mesh.edges()[edge as usize];
        let is_shared = ends.iter().all(|end| self.is_on_line(*end));
        let part = self.part(is_shared);
        let part = if ends[0] == vertex { part } else { 1.0 - part };
        self.drawing.on_edge(edge, part)
    }

    /// How far a line is on the way to what is opposite.
    ///
    /// # Arguments
    ///
    /// * `is_shared` - Whether another line comes from there: both then stop half way.
    fn part(&self, is_shared: bool) -> f32 {
        match is_shared {
            true => self.slide / 2.0,
            false => self.slide,
        }
    }

    /// Whether a selected edge ends at a vertex.
    ///
    /// # Arguments
    ///
    /// * `vertex` - The vertex.
    fn is_on_line(&self, vertex: u32) -> bool {
        let edges = self.topology.vertex_edges(vertex).iter();
        edges
            .into_iter()
            .any(|edge| self.selection.edges[*edge as usize])
    }
}
