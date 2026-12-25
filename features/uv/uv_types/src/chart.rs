use crate::groups::Groups;
use crate::islands::fold;
use edit_mesh_types::{Domain, EditMesh, Topology, names, triangulate};
use glam::Vec3;
use std::collections::HashMap;

/// A part of a surface that can be laid flat. A vertex on a seam is there once for each side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chart {
    /// Where each point is on the surface.
    pub positions: Vec<Vec3>,
    /// The points of each triangle, which turn to the left when they are seen from the front.
    pub triangles: Vec<[u32; 3]>,
    /// The corners of the mesh, with the point where each one is.
    pub corners: Vec<(u32, u32)>,
}

impl Chart {
    /// Cuts a part of a surface out. It has its own numbers for corners, for a small part of a
    /// large mesh to stay cheap.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The surface.
    /// * `topology` - How the faces and the edges of the mesh touch.
    /// * `faces` - Faces that are together, see [`islands_of_seams`](crate::islands_of_seams).
    pub fn new(mesh: &EditMesh, topology: &Topology, faces: &[u32]) -> Self {
        let mut chart = Self::default();
        let corners = faces.iter().flat_map(|face| mesh.face(*face).indices());
        let corners: Vec<u32> = corners.collect();
        let places = corners.iter().zip(0..);
        let places: HashMap<u32, u32> = places.map(|(corner, place)| (*corner, place)).collect();
        let mut groups = Groups::new(corners.len());
        let seams = mesh.values::<bool>(Domain::Edge, names::SEAM);
        for corner in &corners {
            let edge = mesh.corner_edge(*corner);
            if seams.is_some_and(|seams| seams[edge as usize]) {
                continue;
            }
            for [one, other] in fold(mesh, topology, edge)
                .into_iter()
                .flat_map(|it| it.ends)
            {
                if let (Some(one), Some(other)) = (places.get(&one), places.get(&other)) {
                    groups.join(*one, *other);
                }
            }
        }
        let mut points = vec![u32::MAX; corners.len()];
        for (place, corner) in corners.iter().enumerate() {
            let point = &mut points[groups.find(place as u32) as usize];
            if *point == u32::MAX {
                *point = chart.positions.len() as u32;
                let vertex = mesh.corner_vertex(*corner);
                chart.positions.push(mesh.position(vertex));
            }
            chart.corners.push((*corner, *point));
        }
        let mut sides = chart.corners.iter();
        for face in faces {
            let count = mesh.face(*face).len();
            let points: Vec<_> = sides
                .by_ref()
                .take(count)
                .map(|(_, point)| *point)
                .collect();
            let places = points.iter().map(|point| chart.positions[*point as usize]);
            let triangles = triangulate(&places.collect::<Vec<_>>());
            let triangles = triangles.into_iter();
            let triangles = triangles.map(|triangle| triangle.map(|corner| points[corner]));
            chart.triangles.extend(triangles);
        }
        chart
    }

    /// The points on its edges. There are none for a closed surface, which cannot be laid flat
    /// without a seam.
    pub fn border(&self) -> Vec<u32> {
        let mut sides: HashMap<[u32; 2], i32> = HashMap::new();
        for [a, b, c] in &self.triangles {
            for [from, to] in [[*a, *b], [*b, *c], [*c, *a]] {
                *sides.entry([from.min(to), from.max(to)]).or_default() += 1;
            }
        }
        let alone = sides.into_iter().filter(|(_, count)| *count == 1);
        let mut points: Vec<_> = alone.flat_map(|(ends, _)| ends).collect();
        points.sort_unstable();
        points.dedup();
        points
    }

    /// The area of the surface.
    pub fn area(&self) -> f32 {
        let areas = self.triangles.iter().map(|triangle| {
            let [a, b, c] = triangle.map(|point| self.positions[point as usize]);
            (b - a).cross(c - a).length() / 2.0
        });
        areas.sum()
    }
}
