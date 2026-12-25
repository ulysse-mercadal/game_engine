use crate::common::{agreeing, selected};
use crate::patchwork::{Around, Patchwork};
use crate::slice::{Lines, slice};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::FlatFace;
use modeling_types::{Operation, OperationError};
use std::collections::HashSet;

/// Cuts the selected faces along the selected edges that are inside of them: lines that link their
/// corners, and have no face yet.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.split_by_edges")]
pub struct SplitByEdges;

impl Operation for SplitByEdges {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let is_alone = |edge: &u32| topology.edge_corners(*edge).is_empty();
        let mut lines = Lines::default();
        for edge in selection.elements(Domain::Edge).filter(is_alone) {
            lines.add(mesh.edges()[edge as usize]);
        }
        lines.trim(|vertex| !topology.vertex_corners(vertex).is_empty());
        let mut patchwork = Patchwork::new(mesh);
        let mut is_changed = false;
        for face in selection.elements(Domain::Face) {
            let parts = cut(mesh, &lines, patchwork.around(face));
            if parts.len() > 1 {
                patchwork.replace(face, parts);
                is_changed = true;
            }
        }
        match is_changed {
            true => Ok(agreeing(patchwork.finish())),
            false => Err(OperationError::new(
                "no selected edge goes across a selected face",
            )),
        }
    }
}

/// Cuts a face along the lines that are linked to its corners.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `lines` - All the lines of the mesh.
/// * `around` - The corners of the face.
fn cut(mesh: &EditMesh, lines: &Lines, around: Around) -> Vec<Around> {
    let mut starts = around.iter().map(|(vertex, _)| *vertex);
    if starts.all(|vertex| lines.others(vertex).is_empty()) {
        return vec![around];
    }
    let points: Vec<Vec3> = around.iter().map(|(it, _)| mesh.position(*it)).collect();
    let face = FlatFace::new(&points);
    let place = |vertex: u32| face.flatten(mesh.position(vertex));
    let lines = lines_inside(lines, &around, |ends| {
        let [a, b] = ends.map(place);
        face.contains(a.midpoint(b))
    });
    slice(&face, around, lines, place)
}

/// The lines that are linked to the corners of a face and go inside of it.
///
/// # Arguments
///
/// * `lines` - All the lines.
/// * `around` - The corners.
/// * `is_inside` - Tells whether an edge is inside of the face, from its ends.
fn lines_inside(lines: &Lines, around: &Around, is_inside: impl Fn([u32; 2]) -> bool) -> Lines {
    let mut found = Lines::default();
    let mut waiting: Vec<_> = around.iter().map(|(vertex, _)| *vertex).collect();
    let mut is_known: HashSet<_> = waiting.iter().copied().collect();
    while let Some(vertex) = waiting.pop() {
        let others = lines.others(vertex).iter().copied();
        for other in others.filter(|other| is_inside([vertex, *other])) {
            found.add([vertex, other]);
            waiting.extend(is_known.insert(other).then_some(other));
        }
    }
    found
}
