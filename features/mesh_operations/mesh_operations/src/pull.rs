//! Other ways to extrude what is selected.

use crate::common::{selected_faces, with_selection};
use crate::extrude::{along_normal, pull, turned_along};
use crate::slide::finite;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::{Affine3A, Quat, Vec3};
use mesh_tools_types::{FaceMerger, Selection, thickness_directions};
use modeling_types::{Gesture, Operation, OperationError};

/// How close two directions have to be for faces to be on the same plane, as a cosine.
const FLAT: f32 = 0.99999;

/// Extrudes the selected faces without leaving edges where the sides go on from the faces around: a
/// box gets longer or shorter instead of a second box on it.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.extrude_manifold")]
pub struct ExtrudeManifold {
    /// How far it goes, in meters.
    pub offset: Vec3,
}

impl Operation for ExtrudeManifold {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        let normal = Selection::of(mesh).normal(mesh);
        Self {
            offset: gesture.offset(Some(normal)),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        selected_faces(mesh)?;
        finite(self.offset.element_sum())?;
        Ok(without_flat_sides(&pull(mesh, self.offset)?.mesh))
    }
}

/// The mesh where the sides of an extrusion are one with the faces on the same plane beside them.
///
/// # Arguments
///
/// * `mesh` - The mesh, with what was pulled selected.
fn without_flat_sides(mesh: &EditMesh) -> EditMesh {
    let selection = Selection::of(mesh);
    let topology = Topology::new(mesh);
    let is_side: Vec<_> = (mesh.faces().zip(&selection.faces))
        .map(|(face, is_selected)| {
            let pulled = face
                .vertices()
                .filter(|it| selection.vertices[*it as usize]);
            let pulled = pulled.count();
            !is_selected && pulled > 0 && pulled < face.len()
        })
        .collect();
    let is_flat = |edge: u32| {
        let faces: Vec<_> = topology.edge_faces(edge).collect();
        let [a, b] = faces[..] else {
            return false;
        };
        mesh.face_normal(a).dot(mesh.face_normal(b)).abs() > FLAT
    };
    let has_side = |edge: u32| topology.edge_faces(edge).any(|face| is_side[face as usize]);
    let is_border = |edge: u32| {
        let sides = topology.edge_faces(edge).filter(|it| is_side[*it as usize]);
        sides.count() == 1
    };
    let was_border: Vec<_> = (0..)
        .zip(&selection.vertices)
        .map(|(vertex, is_pulled)| {
            let mut faces = topology.vertex_faces(vertex);
            !is_pulled && faces.any(|face| is_side[face as usize])
        })
        .collect();
    let mut merger = FaceMerger::new(mesh, &topology);
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        if !selection.edges[edge as usize] && is_border(edge) && is_flat(edge) {
            merger.merge(edge, |edge| has_side(edge) && is_flat(edge));
        }
    }
    merger.finish(|vertex, _, others| {
        let [one, other] = others.map(|other| mesh.position(other) - mesh.position(vertex));
        let straight = one.normalize_or_zero().dot(other.normalize_or_zero());
        was_border[vertex as usize] && straight.abs() > FLAT
    })
}

/// Extrudes the selection where the surface looks at each vertex, so that it gets thicker instead of
/// only longer.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.extrude_along_normals")]
pub struct ExtrudeAlongNormals {
    /// How far it goes, in meters.
    pub distance: f32,
    /// Moves sharp corners farther, for the thickness to be the same everywhere.
    pub is_even: bool,
}

impl Operation for ExtrudeAlongNormals {
    fn follow(&self, mesh: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            distance: along_normal(mesh, gesture),
            ..*self
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let distance = finite(self.distance)?;
        let faces = selected_faces(mesh)?.faces;
        let faces = Selection::of_faces(mesh, |face| faces[face as usize]);
        let mesh = with_selection(mesh.clone(), &faces);
        let straight = pull(&mesh, Vec3::ZERO)?.mesh;
        let selection = Selection::of(&straight);
        let is_pulled = |face: u32| selection.faces[face as usize];
        let ways = thickness_directions(&straight, &Topology::new(&straight), is_pulled);
        let turned = turned_along(&mesh, &faces, |face| mesh.face_normal(face) * distance);
        let mut pulled = pull(&turned, Vec3::ZERO)?.mesh;
        let positions = pulled.positions_mut();
        for vertex in selection.elements(Domain::Vertex) {
            let way = match self.is_even {
                true => ways[vertex as usize],
                false => ways[vertex as usize].normalize_or_zero(),
            };
            positions[vertex as usize] += way * distance;
        }
        Ok(pulled)
    }
}

/// Extrudes the selection to a point. A vertex appears there if nothing is selected.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.extrude_to")]
pub struct ExtrudeTo {
    /// Where the middle of the selection goes, in the mesh.
    pub point: Vec3,
    /// Turns faces towards the way that they go. Those they start from turn half as much, so that a
    /// tube bends without getting flat.
    pub turns: bool,
}

impl Default for ExtrudeTo {
    fn default() -> Self {
        Self {
            point: Vec3::ZERO,
            turns: true,
        }
    }
}

impl Operation for ExtrudeTo {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if !self.point.is_finite() {
            return Err(OperationError::new("the point is not a number"));
        }
        let selection = Selection::of(mesh);
        if selection.is_empty() {
            return Ok(with_vertex(mesh, self.point));
        }
        let center = selection.center(mesh);
        let offset = self.point - center;
        if !self.turns || !selection.faces.contains(&true) {
            return Ok(pull(mesh, offset)?.mesh);
        }
        let normal = selection.normal(mesh);
        let turn = Quat::from_rotation_arc(normal, offset.normalize_or(normal));
        let half = Quat::IDENTITY.slerp(turn, 0.5);
        let start = turned(mesh, center, half);
        let pulled = pull(&start, offset)?.mesh;
        Ok(turned(&pulled, self.point, half))
    }
}

/// The mesh with its selection turned.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `center` - The point that does not move.
/// * `turn` - How to turn.
fn turned(mesh: &EditMesh, center: Vec3, turn: Quat) -> EditMesh {
    let selection = Selection::of(mesh);
    let place = Affine3A::from_rotation_translation(turn, center - turn * center);
    let mut mesh = mesh.clone();
    mesh.transform(place, |vertex| selection.vertices[vertex as usize]);
    mesh
}

/// The mesh with a new vertex, the only one selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `place` - Where the vertex is.
fn with_vertex(mesh: &EditMesh, place: Vec3) -> EditMesh {
    let mut builder = MeshBuilder::new(mesh);
    builder.copy_all(|place| place);
    let new = builder.vertex(place, Mix::nothing());
    let mesh = builder.finish();
    let selection = Selection::of_vertices(&mesh, |vertex| vertex == new);
    with_selection(mesh, &selection)
}
