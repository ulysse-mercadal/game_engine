use super::moved;
use crate::common::selected;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Topology};
use engine_api::ecs::Component;
use glam::{Mat3, Vec3};
use mesh_tools_types::{Selection, groups};
use modeling_types::{Operation, OperationError};
use std::collections::BTreeMap;

/// Puts the selected vertices on a plane.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.flatten")]
pub struct Flatten {
    /// Which plane.
    pub along: FlattenAlong,
    /// Gives a plane of its own to each group of vertices that edges link, instead of one for all.
    pub each_part: bool,
    /// How far vertices go towards the plane, from 0 to 1.
    pub strength: f32,
    /// The axes of the view, for a plane that faces the user: to the right, up and towards the user.
    pub view: Mat3,
}

impl Default for Flatten {
    fn default() -> Self {
        Self {
            along: FlattenAlong::Closest,
            each_part: false,
            strength: 1.0,
            view: Mat3::IDENTITY,
        }
    }
}

/// The direction that vertices take to a plane.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlattenAlong {
    /// The one that moves them the least.
    #[default]
    Closest,
    /// The one that the selection faces.
    Normal,
    /// The one that the user looks along.
    View,
}

impl Operation for Flatten {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let facing = self.view.inverse().transpose().z_axis.try_normalize();
        if self.along == FlattenAlong::View && facing.is_none() {
            return Err(OperationError::new("the axes of the view are flat"));
        }
        let count = mesh.count(Domain::Vertex);
        let edges = selection.elements(Domain::Edge).filter(|_| self.each_part);
        let links = edges.map(|edge| mesh.edges()[edge as usize]);
        let part = match self.each_part {
            true => groups(count, links),
            false => vec![0; count],
        };
        let mut parts: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for vertex in selection.elements(Domain::Vertex) {
            parts.entry(part[vertex as usize]).or_default().push(vertex);
        }
        let topology = Topology::new(mesh);
        let normal = |vertices: &[u32]| match self.along {
            FlattenAlong::Closest => None,
            FlattenAlong::Normal => normal(mesh, &topology, &selection, vertices),
            FlattenAlong::View => facing,
        };
        let places = parts.values().flat_map(|vertices| {
            let points = vertices.iter().map(|vertex| mesh.position(*vertex));
            let points: Vec<_> = points.collect();
            let (center, closest) = plane_of(&points);
            let normal = normal(vertices).unwrap_or(closest);
            let direction = match self.along {
                FlattenAlong::View => self.view.z_axis,
                _ => normal,
            };
            let per_length = direction.dot(normal).recip();
            let places = points
                .into_iter()
                .map(move |point| point - direction * ((point - center).dot(normal) * per_length));
            vertices.iter().copied().zip(places)
        });
        moved(mesh, places, self.strength)
    }
}

/// Where the selected faces around some vertices look, or all of their faces if none is selected.
/// `None` if they look nowhere.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `selection` - What is selected.
/// * `vertices` - The vertices.
fn normal(
    mesh: &EditMesh,
    topology: &Topology,
    selection: &Selection,
    vertices: &[u32],
) -> Option<Vec3> {
    let faces = vertices.iter();
    let faces = faces.flat_map(|vertex| topology.vertex_faces(*vertex));
    let faces: Vec<_> = faces.collect();
    let normal = |face: &u32| mesh.face_area_normal(*face) / mesh.face(*face).len() as f32;
    let is_selected = |face: &&u32| selection.faces[**face as usize];
    let chosen: Vec3 = faces.iter().filter(is_selected).map(normal).sum();
    let all = || faces.iter().map(normal).sum::<Vec3>().try_normalize();
    chosen.try_normalize().or_else(all)
}

/// The plane that is the closest to some points: their middle and its normal.
///
/// # Arguments
///
/// * `points` - The points, at least one.
pub fn plane_of(points: &[Vec3]) -> (Vec3, Vec3) {
    const TIMES: u32 = 32;
    let center = points.iter().sum::<Vec3>() / points.len() as f32;
    let spread = points.iter().map(|point| {
        let from = *point - center;
        Mat3::from_cols(from * from.x, from * from.y, from * from.z)
    });
    let spread = spread.reduce(|sum, it| sum + it).unwrap_or_default();
    let size = spread.x_axis.x + spread.y_axis.y + spread.z_axis.z;
    if size <= 0.0 {
        return (center, Vec3::Y);
    }
    let inverse = (spread * size.recip() + Mat3::from_diagonal(Vec3::splat(1e-5))).inverse();
    let axes = [inverse.x_axis, inverse.y_axis, inverse.z_axis];
    let longest = axes
        .into_iter()
        .max_by(|a, b| a.length().total_cmp(&b.length()));
    let mut normal = longest.unwrap_or(Vec3::Y).normalize_or(Vec3::Y);
    for _ in 0..TIMES {
        normal = (inverse * normal).normalize_or(normal);
    }
    (center, normal)
}
