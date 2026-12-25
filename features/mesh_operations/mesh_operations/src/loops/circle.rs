use super::chain::{Chain, chains};
use super::moved;
use super::plane::plane_of;
use crate::common::{across, groups, selected};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology, newell_normal};
use engine_api::ecs::Component;
use glam::{Mat3, Vec2, Vec3};
use mesh_tools_types::{FlatFace, Selection};
use modeling_types::{Operation, OperationError};
use std::f32::consts::{PI, TAU};

/// Turns closed lines of edges, and the border of the selected faces, into circles. What is selected
/// inside follows.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.to_circle")]
pub struct ToCircle {
    /// Of the circles, in meters, or 0 for the one that moves the vertices the least.
    pub radius: f32,
    /// Leaves the same angle between the vertices.
    pub is_even: bool,
    /// Puts each circle on a plane, instead of leaving its vertices above and below it.
    pub is_flat: bool,
    /// How far vertices go towards the circle, from 0 to 1.
    pub strength: f32,
}

impl Default for ToCircle {
    fn default() -> Self {
        Self {
            radius: 0.0,
            is_even: true,
            is_flat: true,
            strength: 1.0,
        }
    }
}

impl Operation for ToCircle {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let is_border = |edge: u32| {
            let faces = topology.edge_faces(edge);
            let inside = faces.filter(|face| selection.faces[*face as usize]).count();
            selection.edges[edge as usize] && inside < 2
        };
        let mut lines = chains(mesh, &topology, is_border);
        lines.retain(|line| line.is_closed && line.vertices.len() > 2);
        if lines.is_empty() {
            return Err(OperationError::new(
                "select a closed line of edges, or faces",
            ));
        }
        let circles: Vec<_> = lines.iter().map(|line| self.circle(mesh, line)).collect();
        let mut places: Vec<_> = lines
            .iter()
            .zip(&circles)
            .flat_map(|(line, circle)| line.vertices.iter().copied().zip(circle.iter().copied()))
            .collect();
        places.extend(inside(mesh, &selection, &lines, &circles));
        Ok(moved(mesh, places, self.strength.clamp(0.0, 1.0)))
    }
}

impl ToCircle {
    /// Where the vertices of a line go.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `line` - The line, closed.
    fn circle(&self, mesh: &EditMesh, line: &Chain) -> Vec<Vec3> {
        let points = line.vertices.iter().map(|vertex| mesh.position(*vertex));
        let points: Vec<_> = points.collect();
        let (middle, closest) = plane_of(&points);
        let normal = newell_normal(points.iter().copied());
        let normal = normal.try_normalize().unwrap_or(closest);
        let [right, up] = across(normal);
        let flat = points.iter().map(|point| {
            let from = *point - middle;
            Vec2::new(from.dot(right), from.dot(up))
        });
        let flat: Vec<_> = flat.collect();
        let (center, best) = circle_of(&flat);
        let radius = if self.radius > 0.0 { self.radius } else { best };
        let angles = self.angles(flat.iter().map(|point| *point - center));
        let places = angles.into_iter().zip(&points).map(|(angle, point)| {
            let place = center + Vec2::from_angle(angle) * radius;
            let height = match self.is_flat {
                true => 0.0,
                false => (*point - middle).dot(normal),
            };
            middle + right * place.x + up * place.y + normal * height
        });
        places.collect()
    }

    /// The angles of the vertices of a circle.
    ///
    /// # Arguments
    ///
    /// * `points` - Where they are now, from the center.
    fn angles(&self, points: impl Iterator<Item = Vec2>) -> Vec<f32> {
        let mut angles: Vec<_> = points.map(Vec2::to_angle).collect();
        if !self.is_even {
            return angles;
        }
        for index in 1..angles.len() {
            let turned = angles[index] - angles[index - 1];
            angles[index] = angles[index - 1] + (turned + PI).rem_euclid(TAU) - PI;
        }
        let step = TAU / angles.len() as f32;
        let starts = (0_u16..).zip(&angles);
        let starts = starts.map(|(index, angle)| angle - step * f32::from(index));
        let start = starts.sum::<f32>() / angles.len() as f32;
        let indices = 0..angles.len();
        indices.map(|index| start + step * index as f32).collect()
    }
}

/// The circle that is the closest to some points: its center and its radius.
///
/// # Arguments
///
/// * `points` - The points, around (0, 0).
fn circle_of(points: &[Vec2]) -> (Vec2, f32) {
    let count = points.len() as f32;
    let size = points.iter().map(|point| point.length_squared());
    let size = (size.sum::<f32>() / count).sqrt().max(f32::MIN_POSITIVE);
    let mut sums = (Mat3::ZERO, Vec3::ZERO);
    for point in points {
        let row = (*point / size).extend(1.0);
        sums.0 += Mat3::from_cols(row * row.x, row * row.y, row * row.z);
        sums.1 += row * (*point / size).length_squared();
    }
    let is_known = (sums.0 * count.recip()).determinant() > 1e-4;
    let center = match is_known {
        true => (sums.0.inverse() * sums.1).truncate() / 2.0 * size,
        false => Vec2::ZERO,
    };
    let distances = points.iter().map(|point| point.distance(center));
    (center, distances.sum::<f32>() / count)
}

/// Where the selected vertices inside of circles go: they follow those around them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `lines` - The lines that became circles.
/// * `circles` - Where the vertices of each line go.
fn inside(
    mesh: &EditMesh,
    selection: &Selection,
    lines: &[Chain],
    circles: &[Vec<Vec3>],
) -> Vec<(u32, Vec3)> {
    let edges = selection.elements(Domain::Edge);
    let links = edges.map(|edge| mesh.edges()[edge as usize]);
    let part = groups(mesh.count(Domain::Vertex), links);
    let mut is_on_line = vec![false; part.len()];
    let vertices = lines.iter().flat_map(|line| &line.vertices);
    vertices.for_each(|vertex| is_on_line[*vertex as usize] = true);
    let mut found = Vec::new();
    for (line, circle) in lines.iter().zip(circles) {
        let points = line.vertices.iter().map(|vertex| mesh.position(*vertex));
        let points: Vec<_> = points.collect();
        let face = FlatFace::new(&points);
        let is_inside = |vertex: &u32| {
            !is_on_line[*vertex as usize]
                && part[*vertex as usize] == part[line.vertices[0] as usize]
                && face.contains(face.flatten(mesh.position(*vertex)))
        };
        for vertex in selection.elements(Domain::Vertex).filter(is_inside) {
            let place = mesh.position(vertex);
            let weights = face.weights(face.flatten(place));
            let moves = circle.iter().zip(&points).zip(weights);
            let moves = moves.map(|((new, old), weight)| (*new - *old) * weight);
            found.push((vertex, place + moves.sum::<Vec3>()));
        }
    }
    found
}
