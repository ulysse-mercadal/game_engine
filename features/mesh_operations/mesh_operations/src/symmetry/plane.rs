//! Cuts what is selected along a plane.

use crate::drawing::Drawing;
use edit_mesh_types::{Domain, EditMesh, FaceCorners, Topology};
use glam::Vec3;
use mesh_tools_types::Selection;

/// The mesh with new vertices and edges where the selected edges and faces go through the plane
/// across an axis, at the origin. The vertices that it had keep their numbers, and the new ones are
/// exactly on the plane.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `axis` - The number of the axis, 0 for X.
pub fn cut_at_origin(mesh: &EditMesh, selection: &Selection, axis: usize) -> EditMesh {
    let topology = Topology::new(mesh);
    let mut drawing = Drawing::new(mesh, &topology);
    let away = |vertex: u32| mesh.position(vertex)[axis];
    let mut crossing = vec![None; mesh.count(Domain::Edge)];
    for edge in selection.elements(Domain::Edge) {
        let [a, b] = mesh.edges()[edge as usize].map(away);
        if a * b < 0.0 {
            crossing[edge as usize] = Some(drawing.new_on_edge(edge, a / (a - b)));
        }
    }
    let on_plane = |face: &FaceCorners| -> Vec<u32> {
        let corners = face.vertices().filter(|vertex| away(*vertex) == 0.0);
        let crossed = face.edges().filter_map(|edge| crossing[edge as usize]);
        corners.chain(crossed).collect()
    };
    for face in selection.elements(Domain::Face) {
        let corners = mesh.face(face);
        let mut points = on_plane(&corners);
        let is_beside = |sign: f32| corners.vertices().any(|vertex| away(vertex) * sign > 0.0);
        if !is_beside(1.0) || !is_beside(-1.0) {
            continue;
        }
        let along = Vec3::AXES[axis].cross(mesh.face_normal(face));
        points.sort_by(|a, b| {
            let [a, b] = [a, b].map(|it| drawing.place(*it).dot(along));
            a.total_cmp(&b)
        });
        for ends in points.windows(2) {
            drawing.line(face, [ends[0], ends[1]]);
        }
    }
    let count = mesh.count(Domain::Vertex);
    let mut cut = drawing.finish().mesh;
    for place in &mut cut.positions_mut()[count..] {
        place[axis] = 0.0;
    }
    cut
}
