use crate::common::{agreeing_with_faces, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, newell_normal};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{CrossedLines, FaceMerger, angle_between, seen_edges};
use modeling_types::{Operation, OperationError};
use std::f32::consts::FRAC_PI_2;

/// Makes faces with four sides of the selected triangles, two by two, those that make the best
/// rectangles first.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.triangles_to_quads")]
pub struct TrianglesToQuads {
    /// The largest angle between two triangles that become one face, in radians.
    pub bend: f32,
    /// How far from a right angle the corners of a face can be, in radians.
    pub skew: f32,
    /// The lines that can be between them.
    pub crossed: CrossedLines,
}

impl Default for TrianglesToQuads {
    fn default() -> Self {
        Self {
            bend: 40_f32.to_radians(),
            skew: 40_f32.to_radians(),
            crossed: CrossedLines::default(),
        }
    }
}

impl Operation for TrianglesToQuads {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        let stays = seen_edges(mesh, &topology, self.crossed);
        let is_triangle =
            |face: &u32| selection.faces[*face as usize] && mesh.face(*face).len() == 3;
        let edges = (0..mesh.count(Domain::Edge) as u32).filter(|edge| !stays[*edge as usize]);
        let edges = edges.filter(|edge| topology.edge_faces(*edge).all(|face| is_triangle(&face)));
        let pairs = edges.filter_map(|edge| Some((self.error(mesh, &topology, edge)?, edge)));
        let mut pairs: Vec<_> = pairs.collect();
        pairs.sort_by(|one, other| one.0.total_cmp(&other.0).then(one.1.cmp(&other.1)));
        let mut merger = FaceMerger::new(mesh, &topology);
        let mut is_used = vec![false; mesh.count(Domain::Face)];
        let mut is_changed = false;
        for (_, edge) in pairs {
            let faces: Vec<_> = topology.edge_faces(edge).collect();
            if faces.iter().any(|face| is_used[*face as usize]) {
                continue;
            }
            if merger.merge(edge, |other| other == edge).is_some() {
                faces.iter().for_each(|face| is_used[*face as usize] = true);
                is_changed = true;
            }
        }
        match is_changed {
            true => Ok(agreeing_with_faces(merger.finish(|_, _, _| false))),
            false => Err(OperationError::new("no two triangles make a good face")),
        }
    }
}

impl TrianglesToQuads {
    /// How far the face made of the two triangles of an edge is from a flat rectangle. `None` if
    /// it is too far, or if a corner would go inside.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `topology` - The topology of `mesh`.
    /// * `edge` - An edge between two triangles.
    fn error(&self, mesh: &EditMesh, topology: &Topology, edge: u32) -> Option<f32> {
        let [one, other] = *topology.edge_corners(edge) else {
            return None;
        };
        let place = |corner: u32| mesh.position(mesh.corner_vertex(corner));
        let points = [
            place(one),
            place(topology.previous(other)),
            place(other),
            place(topology.previous(one)),
        ];
        let faces = [one, other].map(|corner| mesh.face_area_normal(topology.corner_face(corner)));
        let bend = angle_between(faces[0], faces[1]);
        let skew = skew(points)?;
        (bend <= self.bend && skew <= self.skew).then_some(bend + skew)
    }
}

/// How far from a right angle the worst corner of a face with four sides is, in radians. `None` if
/// a corner goes inside.
///
/// # Arguments
///
/// * `points` - The points around the face.
fn skew(points: [Vec3; 4]) -> Option<f32> {
    let normal = newell_normal(points.into_iter());
    let mut worst = 0.0_f32;
    for corner in 0..4 {
        let before = points[(corner + 3) % 4] - points[corner];
        let after = points[(corner + 1) % 4] - points[corner];
        if after.cross(before).dot(normal) <= 0.0 {
            return None;
        }
        worst = worst.max((angle_between(before, after) - FRAC_PI_2).abs());
    }
    Some(worst)
}
