use crate::common::{selected, selected_faces, with_selection};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use engine_api::ecs::Component;
use glam::{Affine3A, Vec3};
use mesh_tools_types::Selection;
use modeling_types::{Gesture, Operation, OperationError};

/// Copies what is selected, and moves the copy.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.duplicate")]
pub struct Duplicate {
    /// How far the copy goes, in meters.
    pub offset: Vec3,
}

impl Operation for Duplicate {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            offset: gesture.offset(None),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let mut builder = MeshBuilder::new(mesh);
        builder.copy_all(|position| position);
        let first = builder.vertex_count() as u32;
        copy_selected(
            &mut builder,
            &selection,
            Affine3A::from_translation(self.offset),
        );
        let mesh = builder.finish();
        let selection = Selection::of_vertices(&mesh, |vertex| vertex >= first);
        Ok(with_selection(mesh, &selection))
    }
}

/// Adds a copy of the selected elements.
///
/// # Arguments
///
/// * `builder` - Where to add it.
/// * `selection` - What to copy.
/// * `place` - Moves and turns the copy from what it copies.
pub(crate) fn copy_selected(builder: &mut MeshBuilder, selection: &Selection, place: Affine3A) {
    let mesh = builder.source();
    let mut vertices = vec![0; mesh.count(Domain::Vertex)];
    for vertex in selection.elements(Domain::Vertex) {
        let place = place.transform_point3(mesh.position(vertex));
        vertices[vertex as usize] = builder.vertex(place, Mix::copy(vertex));
    }
    for edge in selection.elements(Domain::Edge) {
        let ends = mesh.edges()[edge as usize].map(|end| vertices[end as usize]);
        builder.edge(ends, Mix::copy(edge));
    }
    for face in selection.elements(Domain::Face) {
        if let Some(copy) = builder.copy_face(face, |vertex| vertices[vertex as usize]) {
            builder.turn_normals(copy, place.matrix3.into());
        }
    }
}

/// Detaches the selected faces from the others. They stay in the same mesh.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.split")]
pub struct Split;

impl Operation for Split {
    /// Only the selected faces are detached, with copies of the edges and the vertices
    /// that they share with others. Edges and vertices that are selected without a face
    /// stay where they are.
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let selection = Selection::of_faces(mesh, |face| selection.faces[face as usize]);
        let mut stays = vec![false; mesh.count(Domain::Vertex)];
        let mut is_needed = vec![false; mesh.count(Domain::Edge)];
        for (index, face) in mesh.faces().enumerate() {
            if !selection.faces[index] {
                face.edges()
                    .for_each(|edge| is_needed[edge as usize] = true);
            }
        }
        for (edge, ends) in mesh.edges().iter().enumerate() {
            is_needed[edge] |= !selection.edges[edge];
            if is_needed[edge] {
                ends.iter().for_each(|end| stays[*end as usize] = true);
            }
        }
        for (stays, is_selected) in stays.iter_mut().zip(&selection.vertices) {
            *stays |= !is_selected;
        }
        let mut builder = MeshBuilder::new(mesh);
        let vertices = (0..).zip(stays);
        let vertices: Vec<_> = vertices
            .map(|(vertex, stays)| stays.then(|| builder.copy_vertex(vertex)))
            .collect();
        for (edge, ends) in (0..).zip(mesh.edges()) {
            if let ([Some(a), Some(b)], true) = (
                ends.map(|end| vertices[end as usize]),
                is_needed[edge as usize],
            ) {
                builder.edge([a, b], Mix::copy(edge));
            }
        }
        for face in 0..mesh.count(Domain::Face) as u32 {
            if !selection.faces[face as usize] {
                builder.copy_face(face, |vertex| vertices[vertex as usize].unwrap_or_default());
            }
        }
        let first = builder.vertex_count() as u32;
        copy_selected(&mut builder, &selection, Affine3A::IDENTITY);
        let mesh = builder.finish();
        let selection = Selection::of_vertices(&mesh, |vertex| vertex >= first);
        Ok(with_selection(mesh, &selection))
    }
}
