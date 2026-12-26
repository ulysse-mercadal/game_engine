//! What builds a surface element by element.

use crate::common::{Elements, agreeing, with_selection, without_selection};
use crate::patchwork::{Around, Patchwork};
use crate::{Delete, Removed};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Mix, Topology, names};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::{Operation, OperationError};
use std::slice;

/// Adds a triangle between an edge of the border and a point.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.build_face")]
pub struct BuildFace {
    /// The number of the edge. It has one face at most.
    pub edge: u32,
    /// Where the new corner is. A vertex that is there already is used.
    pub point: Vec3,
    /// When the edge has a triangle, makes one face with four sides of both, if it has no hollow.
    pub joins_triangles: bool,
    /// The face looks against this direction if the edge has no other face to follow.
    pub direction: Vec3,
}

impl Default for BuildFace {
    fn default() -> Self {
        Self {
            edge: 0,
            point: Vec3::ZERO,
            joins_triangles: true,
            direction: Vec3::NEG_Y,
        }
    }
}

impl Operation for BuildFace {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let ends = mesh.edges().get(self.edge as usize);
        let ends = *ends.ok_or_else(|| OperationError::new("the mesh does not have this edge"))?;
        if !self.point.is_finite() {
            return Err(OperationError::new("the point is not a place"));
        }
        let topology = Topology::new(mesh);
        let mut patchwork = Patchwork::new(mesh);
        let known = vertex_at(mesh, self.point);
        if known.is_some_and(|known| ends.contains(&known)) {
            return Err(OperationError::new("choose a point beside the edge"));
        }
        let between = Mix::between(ends[0], ends[1], 0.5);
        let point = known.unwrap_or_else(|| patchwork.vertex(self.point, between));
        match topology.edge_corners(self.edge) {
            [] => {
                let [a, b] = ends.map(|end| mesh.position(end));
                let normal = (b - a).cross(self.point - a);
                let is_turned = normal.dot(self.direction) > 0.0;
                let [a, b] = if is_turned { [ends[1], ends[0]] } else { ends };
                let around = [a, b, point].map(|vertex| (vertex, Mix::nothing()));
                patchwork.add(around.to_vec(), Mix::nothing());
            }
            [corner] if is_around(mesh, topology.corner_face(*corner), known) => {
                return Err(OperationError::new(
                    "the face of the edge goes there already",
                ));
            }
            [corner] => self.go_on(&mut patchwork, mesh, &topology, *corner, point),
            _ => return Err(OperationError::new("the edge has two faces already")),
        }
        let mesh = agreeing(patchwork.finish());
        let selection = Selection::of_vertices(&mesh, |vertex| vertex == point);
        Ok(with_selection(mesh, &selection))
    }
}

impl BuildFace {
    /// Goes on from the face of the edge.
    ///
    /// # Arguments
    ///
    /// * `patchwork` - Gets the new face.
    /// * `mesh` - The mesh.
    /// * `topology` - Its topology.
    /// * `corner` - The corner of the face that the edge starts from.
    /// * `point` - The vertex to go to.
    fn go_on(
        &self,
        patchwork: &mut Patchwork,
        mesh: &EditMesh,
        topology: &Topology,
        corner: u32,
        point: u32,
    ) {
        let face = topology.corner_face(corner);
        let mut around = patchwork.around(face);
        around.rotate_left((corner - mesh.face(face).indices().start) as usize);
        let new = (point, Mix::between(corner, topology.next(corner), 0.5));
        let is_there = around.iter().any(|(vertex, _)| *vertex == point);
        if self.joins_triangles && around.len() == 3 && !is_there {
            let joined = [&around[..1], slice::from_ref(&new), &around[1..]].concat();
            if self.has_no_hollow(mesh, &joined, point) {
                patchwork.remove_edge([around[0].0, around[1].0]);
                patchwork.replace(face, vec![joined]);
                return;
            }
        }
        let triangle = vec![around[1].clone(), around[0].clone(), new];
        patchwork.add(triangle, Mix::copy(face));
    }

    /// Whether every corner of a face turns the same way.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `around` - The corners of the face.
    /// * `new` - The vertex that is at the point.
    fn has_no_hollow(&self, mesh: &EditMesh, around: &Around, new: u32) -> bool {
        let place = |index: usize| match around[index % around.len()].0 {
            vertex if vertex == new => self.point,
            vertex => mesh.position(vertex),
        };
        let turn = |index: usize| {
            let corner = place(index + 1);
            (corner - place(index)).cross(place(index + 2) - corner)
        };
        let turns: Vec<_> = (0..around.len()).map(turn).collect();
        let normal: Vec3 = turns.iter().sum();
        turns.iter().all(|turn| turn.dot(normal) > 0.0)
    }
}

/// Whether a face has a vertex.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `face` - The face.
/// * `vertex` - The vertex, if there is one.
fn is_around(mesh: &EditMesh, face: u32, vertex: Option<u32>) -> bool {
    let face = mesh.face(face);
    vertex.is_some_and(|vertex| face.vertices().any(|it| it == vertex))
}

/// The visible vertex that is at a place, if there is one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `place` - The place.
fn vertex_at(mesh: &EditMesh, place: Vec3) -> Option<u32> {
    const CLOSE: f32 = 1e-5;
    let hidden = mesh.values::<bool>(Domain::Vertex, names::HIDDEN);
    let is_seen = |vertex: u32| hidden.is_none_or(|hidden| !hidden[vertex as usize]);
    let mut vertices = (0..).zip(mesh.positions());
    let found = vertices.find(|(vertex, it)| it.distance(place) < CLOSE && is_seen(*vertex));
    found.map(|(vertex, _)| vertex)
}

/// Puts a vertex somewhere else.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.place_vertex")]
pub struct PlaceVertex {
    /// The number of the vertex.
    pub vertex: u32,
    /// Where it goes, in the mesh.
    pub point: Vec3,
}

impl Operation for PlaceVertex {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if self.vertex as usize >= mesh.count(Domain::Vertex) {
            return Err(OperationError::new("the mesh does not have this vertex"));
        }
        if !self.point.is_finite() {
            return Err(OperationError::new("the point is not a place"));
        }
        let mut mesh = mesh.clone();
        mesh.positions_mut()[self.vertex as usize] = self.point;
        let selection = Selection::of_vertices(&mesh, |vertex| vertex == self.vertex);
        Ok(with_selection(mesh, &selection))
    }
}

/// Removes a single element, whatever is selected, with what cannot stay without it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.remove_element")]
pub struct RemoveElement {
    /// What the element is.
    pub what: Elements,
    /// Its number.
    pub element: u32,
}

impl Operation for RemoveElement {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let domain = self.what.domain();
        let hidden = mesh.values::<bool>(domain, names::HIDDEN);
        let is_seen = hidden.is_none_or(|hidden| hidden.get(self.element as usize) == Some(&false));
        if self.element as usize >= mesh.count(domain) || !is_seen {
            return Err(OperationError::new("the mesh does not have this element"));
        }
        let is_it = |element: u32| element == self.element;
        let (selection, what) = match self.what {
            Elements::Vertices => (Selection::of_vertices(mesh, is_it), Removed::Vertices),
            Elements::Edges => (Selection::of_edges(mesh, is_it), Removed::Edges),
            Elements::Faces => (Selection::of_faces(mesh, is_it), Removed::Faces),
        };
        let alone = with_selection(without_selection(mesh.clone()), &selection);
        Delete { what }.apply(&alone)
    }
}
