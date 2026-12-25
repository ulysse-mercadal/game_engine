use crate::common::{agreeing, is_hidden, selected};
use crate::patchwork::{Around, Patchwork};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::FlatFace;
use modeling_types::{Operation, OperationError};
use std::collections::HashSet;

/// Cuts the faces that have several selected vertices, from each one to the next one around the
/// face. No cut goes outside of its face.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.connect_pairs")]
pub struct ConnectPairs;

impl Operation for ConnectPairs {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let edges = mesh.edges().iter();
        let mut linked: HashSet<_> = edges.map(|[a, b]| [*a.min(b), *a.max(b)]).collect();
        let mut patchwork = Patchwork::new(mesh);
        let mut is_changed = false;
        for face in 0..mesh.count(Domain::Face) as u32 {
            let corners = mesh.face(face);
            let vertices = corners.vertices();
            let taken = vertices.filter(|vertex| selection.vertices[*vertex as usize]);
            if taken.count() < 2 || is_hidden(mesh, face) {
                continue;
            }
            let around = patchwork.around(face);
            let sides = 0..around.len();
            let sides = sides.filter(|side| selection.vertices[around[*side].0 as usize]);
            let parts = cut_between(mesh, &around, &sides.collect::<Vec<_>>(), &mut linked);
            if parts.len() > 1 {
                patchwork.replace(face, parts);
                is_changed = true;
            }
        }
        match is_changed {
            true => Ok(agreeing(patchwork.finish())),
            false => Err(OperationError::new("no face has two vertices to connect")),
        }
    }
}

/// Cuts a face from each corner of a list to the next one, where this stays inside of the face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `around` - The corners of the face.
/// * `sides` - The positions of the corners to connect, in order.
/// * `linked` - The ends of the edges that are there, the lowest one first. The new ones are added.
fn cut_between(
    mesh: &EditMesh,
    around: &Around,
    sides: &[usize],
    linked: &mut HashSet<[u32; 2]>,
) -> Vec<Around> {
    let points: Vec<Vec3> = around.iter().map(|(it, _)| mesh.position(*it)).collect();
    let face = FlatFace::new(&points);
    let mut parts = Vec::new();
    let mut rest = Around::new();
    let nexts = sides.iter().cycle().skip(1);
    for (start, end) in sides.iter().zip(nexts) {
        let length = (end + around.len() - start) % around.len() + 1;
        let part = around.iter().cycle().skip(*start).take(length);
        let [a, b] = [start, end].map(|side| around[*side].0);
        let ends = [a.min(b), a.max(b)];
        if !linked.contains(&ends) && face.links(*start, *end) {
            linked.insert(ends);
            parts.push(part.cloned().collect());
            rest.push(around[*start].clone());
        } else {
            rest.extend(part.take(length - 1).cloned());
        }
    }
    parts.push(rest);
    parts
}
