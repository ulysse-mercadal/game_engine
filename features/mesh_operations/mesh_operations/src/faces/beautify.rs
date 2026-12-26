use crate::common::{agreeing_with_faces, selected_faces};
use crate::patchwork::{Around, Patchwork};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, newell_normal};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{CrossedLines, angle_between, seen_edges};
use modeling_types::{Operation, OperationError};
use std::collections::{BTreeMap, BTreeSet};

/// How much better the smallest angle has to get for an edge to turn, in radians.
const GAIN: f32 = 1e-4;

/// Turns the edges between the selected triangles until these are as even as they can be.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.beautify")]
pub struct Beautify {
    /// The largest angle between two triangles whose edge can turn, in radians.
    pub angle: f32,
}

impl Default for Beautify {
    fn default() -> Self {
        Self {
            angle: 10_f32.to_radians(),
        }
    }
}

impl Operation for Beautify {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let topology = Topology::new(mesh);
        let stays = seen_edges(mesh, &topology, CrossedLines::default());
        let patchwork = Patchwork::new(mesh);
        let is_triangle = |face: u32| selection.faces[face as usize] && mesh.face(face).len() == 3;
        let faces = 0..mesh.count(Domain::Face) as u32;
        let triangles = faces.filter(|face| is_triangle(*face));
        let mut edges: BTreeMap<_, _> = (0..mesh.count(Domain::Edge) as u32)
            .map(|edge| (sorted(mesh.edges()[edge as usize]), Vec::new()))
            .collect();
        let triangles: BTreeMap<_, _> = triangles
            .map(|face| (face, patchwork.around(face)))
            .collect();
        for (face, around) in &triangles {
            for side in 0..3 {
                let ends = sorted([around[side].0, around[(side + 1) % 3].0]);
                edges.entry(ends).or_default().push(*face);
            }
        }
        let free = (0..).zip(mesh.edges()).filter(|(edge, _)| {
            let mut faces = topology.edge_faces(*edge);
            !stays[*edge as usize] && faces.all(is_triangle)
        });
        let free: BTreeSet<_> = free.map(|(_, ends)| sorted(*ends)).collect();
        let mut surface = Triangles {
            mesh,
            triangles,
            waiting: free.clone(),
            free,
            edges,
            angle: self.angle.max(0.0),
        };
        while let Some(ends) = surface.waiting.pop_first() {
            surface.turn(ends);
        }
        Ok(agreeing_with_faces(surface.finish(patchwork)))
    }
}

/// The triangles of a mesh while the edges between them turn.
struct Triangles<'a> {
    mesh: &'a EditMesh,
    /// The corners of each triangle, by face.
    triangles: BTreeMap<u32, Around>,
    /// The triangles of each edge. An edge of other faces has none, but it is there.
    edges: BTreeMap<[u32; 2], Vec<u32>>,
    /// The edges that can turn.
    free: BTreeSet<[u32; 2]>,
    /// The ones to look at.
    waiting: BTreeSet<[u32; 2]>,
    /// The largest angle between two triangles whose edge can turn, in radians.
    angle: f32,
}

impl Triangles<'_> {
    /// Turns an edge if its triangles get better.
    ///
    /// # Arguments
    ///
    /// * `ends` - The vertices of the edge.
    fn turn(&mut self, ends: [u32; 2]) {
        let Some([one, other]) = self.edges.get(&ends).map(Vec::as_slice) else {
            return;
        };
        let faces = [*one, *other];
        let [first, second] = faces.map(|face| turned_to(&self.triangles[&face], ends));
        let new = sorted([first[2].0, second[2].0]);
        if first[0].0 == second[0].0 || self.edges.contains_key(&new) {
            return;
        }
        let before = [&first, &second].map(|around| self.points(around));
        let turned = [
            vec![first[2].clone(), first[0].clone(), second[2].clone()],
            vec![second[2].clone(), second[0].clone(), first[2].clone()],
        ];
        let after = turned.each_ref().map(|around| self.points(around));
        if !self.is_better(before, after) {
            return;
        }
        self.edges.remove(&ends);
        self.free.remove(&ends);
        self.edges.insert(new, faces.to_vec());
        self.free.insert(new);
        let [a, b] = [&first[1].0, &second[1].0];
        for (side, from, to) in [
            (sorted([*a, first[2].0]), faces[0], faces[1]),
            (sorted([*b, second[2].0]), faces[1], faces[0]),
        ] {
            let around = self.edges.get_mut(&side).into_iter().flatten();
            around
                .filter(|face| **face == from)
                .for_each(|face| *face = to);
        }
        for (face, around) in faces.into_iter().zip(turned) {
            for side in 0..3 {
                let ends = sorted([around[side].0, around[(side + 1) % 3].0]);
                if ends != new && self.free.contains(&ends) {
                    self.waiting.insert(ends);
                }
            }
            self.triangles.insert(face, around);
        }
    }

    /// Whether two triangles are worth replacing by two others.
    ///
    /// # Arguments
    ///
    /// * `before` - The points of the triangles.
    /// * `after` - The points of those that would replace them.
    fn is_better(&self, before: [[Vec3; 3]; 2], after: [[Vec3; 3]; 2]) -> bool {
        let normals = |triangles: [[Vec3; 3]; 2]| triangles.map(|it| newell_normal(it.into_iter()));
        let [old, new] = [normals(before), normals(after)];
        let whole = old[0] + old[1];
        let smallest =
            |[one, other]: [[Vec3; 3]; 2]| smallest_angle(one).min(smallest_angle(other));
        angle_between(old[0], old[1]) <= self.angle
            && new.iter().all(|normal| normal.dot(whole) > 0.0)
            && smallest(after) > smallest(before) + GAIN
    }

    /// The points of a triangle.
    ///
    /// # Arguments
    ///
    /// * `around` - Its corners.
    fn points(&self, around: &Around) -> [Vec3; 3] {
        [0, 1, 2].map(|side| self.mesh.position(around[side].0))
    }

    /// The mesh with the new triangles.
    ///
    /// # Arguments
    ///
    /// * `patchwork` - The mesh as it was.
    fn finish(self, mut patchwork: Patchwork) -> EditMesh {
        for ends in self.mesh.edges() {
            if !self.edges.contains_key(&sorted(*ends)) {
                patchwork.remove_edge(*ends);
            }
        }
        for (face, around) in self.triangles {
            patchwork.replace(face, vec![around]);
        }
        patchwork.finish()
    }
}

/// The corners of a triangle, with the one that is not on an edge at the end.
///
/// # Arguments
///
/// * `around` - The corners.
/// * `ends` - The vertices of the edge.
fn turned_to(around: &Around, ends: [u32; 2]) -> Around {
    let mut around = around.clone();
    let far = around.iter().position(|(vertex, _)| !ends.contains(vertex));
    around.rotate_left(far.map_or(0, |far| far + 1));
    around
}

/// The smallest angle of a triangle, in radians.
///
/// # Arguments
///
/// * `points` - Its points.
fn smallest_angle(points: [Vec3; 3]) -> f32 {
    let angles = [0, 1, 2].map(|corner| {
        let place = points[corner];
        angle_between(
            points[(corner + 1) % 3] - place,
            points[(corner + 2) % 3] - place,
        )
    });
    angles.into_iter().fold(f32::MAX, f32::min)
}

/// The ends of an edge, the lowest one first.
///
/// # Arguments
///
/// * `ends` - The ends.
fn sorted(ends: [u32; 2]) -> [u32; 2] {
    [ends[0].min(ends[1]), ends[0].max(ends[1])]
}
