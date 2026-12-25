//! Cuts what is selected along a plane.

use crate::drawing::{Drawing, Drawn};
use edit_mesh_types::{Domain, EditMesh, FaceCorners, Topology};
use glam::Vec3;
use mesh_tools_types::Selection;

/// A plane that goes on without end.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    /// The direction that it looks to, of length 1.
    pub normal: Vec3,
    /// How far it is from the origin along the normal.
    pub offset: f32,
    /// Points closer than this are on the plane.
    pub near: f32,
}

impl Plane {
    /// How far a point is in front of the plane. Below 0, it is behind, and 0 is on it.
    ///
    /// # Arguments
    ///
    /// * `point` - The point.
    pub fn away(&self, point: Vec3) -> f32 {
        let away = point.dot(self.normal) - self.offset;
        if away.abs() <= self.near { 0.0 } else { away }
    }
}

/// The mesh with new vertices and edges where the selected edges and faces go through a plane. The
/// vertices that it had keep their numbers.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `plane` - The plane.
pub fn cut_along(mesh: &EditMesh, selection: &Selection, plane: Plane) -> Drawn {
    let topology = Topology::new(mesh);
    let mut drawing = Drawing::new(mesh, &topology);
    let away = |vertex: u32| plane.away(mesh.position(vertex));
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
        let along = plane.normal.cross(mesh.face_normal(face));
        points.sort_by(|a, b| {
            let [a, b] = [a, b].map(|it| drawing.place(*it).dot(along));
            a.total_cmp(&b)
        });
        for ends in points.windows(2) {
            drawing.line(face, [ends[0], ends[1]]);
        }
    }
    drawing.finish()
}
