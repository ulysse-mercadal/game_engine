use crate::common::{region_border, selected_faces, with_selection};
use crate::extrude::ring_faces;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Selection, inset_point};
use modeling_types::{Gesture, Operation, OperationError};
use std::collections::HashMap;

/// Adds a band inside of the selected faces, along their border.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.inset")]
pub struct Inset {
    pub thickness: f32,
    /// How far the inside moves out of the surface.
    pub depth: f32,
    /// Each face gets its own band, instead of one around all of them.
    pub each_face: bool,
}

impl Operation for Inset {
    /// It grows when the mouse comes closer to the center.
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            thickness: gesture.typed.unwrap_or(-gesture.away).max(0.0),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        if self.each_face {
            let place = |corner| {
                let normal = mesh.face_normal(topology.corner_face(corner));
                inset_point(mesh, &topology, corner, self.thickness) + normal * self.depth
            };
            return Ok(ring_faces(mesh, &selection, place));
        }
        Ok(self.region(mesh, &topology, &selection))
    }
}

impl Inset {
    fn region(&self, mesh: &EditMesh, topology: &Topology, selection: &Selection) -> EditMesh {
        let border = region_border(topology, &selection.faces, mesh.count(Domain::Edge));
        let mut inward: HashMap<u32, Vec<Vec3>> = HashMap::new();
        for corner in &border {
            let ends = [*corner, topology.next(*corner)].map(|it| mesh.corner_vertex(it));
            let side = mesh.position(ends[1]) - mesh.position(ends[0]);
            let normal = mesh.face_normal(topology.corner_face(*corner));
            let direction = normal.cross(side).normalize_or_zero();
            ends.iter()
                .for_each(|end| inward.entry(*end).or_default().push(direction));
        }
        let mut lift = vec![Vec3::ZERO; mesh.count(Domain::Vertex)];
        for face in selection.elements(Domain::Face) {
            let normal = mesh.face_normal(face);
            let face = mesh.face(face);
            face.vertices()
                .for_each(|vertex| lift[vertex as usize] += normal);
        }
        let mut builder = MeshBuilder::new(mesh);
        for vertex in 0..mesh.count(Domain::Vertex) as u32 {
            builder.copy_vertex(vertex);
        }
        // Vertices of the border are there twice, and those inside only move.
        let mut inside: Vec<_> = (0..mesh.count(Domain::Vertex) as u32).collect();
        for vertex in selection.elements(Domain::Vertex) {
            let depth = lift[vertex as usize].normalize_or_zero() * self.depth;
            let place = mesh.position(vertex) + depth;
            match inward.get(&vertex) {
                Some(directions) => {
                    let place = place + meeting(directions) * self.thickness;
                    inside[vertex as usize] = builder.vertex(place, Mix::copy(vertex));
                }
                None => builder.set_position(vertex, place),
            }
        }
        for (edge, ends) in (0..).zip(mesh.edges()) {
            let mut faces = topology.edge_faces(edge).peekable();
            let is_outside = |face| !selection.faces[face as usize];
            if faces.peek().is_none() || faces.any(is_outside) {
                builder.edge(*ends, Mix::copy(edge));
            }
        }
        for index in 0..mesh.count(Domain::Face) as u32 {
            match selection.faces[index as usize] {
                true => builder.copy_face(index, |vertex| inside[vertex as usize]),
                false => builder.copy_face(index, |vertex| vertex),
            };
        }
        for corner in &border {
            let next = topology.next(*corner);
            let [a, b] = [*corner, next].map(|corner| mesh.corner_vertex(corner));
            let ring = [
                (a, *corner),
                (b, next),
                (inside[b as usize], next),
                (inside[a as usize], *corner),
            ];
            let ring = ring.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
            let edge = mesh.corner_edge(*corner);
            builder.edge([a, b], Mix::copy(edge));
            builder.face(ring, Mix::copy(topology.corner_face(*corner)));
        }
        let selected = &selection.faces;
        let mesh = builder.finish();
        let is_selected = |face| selected.get(face as usize) == Some(&true);
        let selection = Selection::of_faces(&mesh, is_selected);
        with_selection(mesh, &selection)
    }
}

/// A move that goes one meter along each direction.
fn meeting(directions: &[Vec3]) -> Vec3 {
    // Sides that almost touch each other would meet very far.
    const LONGEST: f32 = 5.0;
    let sum: Vec3 = directions.iter().sum();
    let average = sum.normalize_or_zero();
    let gained = directions.iter().map(|direction| direction.dot(average));
    let gained = gained.sum::<f32>() / directions.len() as f32;
    average / gained.max(1.0 / LONGEST)
}
