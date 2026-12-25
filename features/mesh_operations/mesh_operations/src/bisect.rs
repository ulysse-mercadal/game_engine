use crate::common::{selected, with_selection};
use crate::fill::{is_face, rings, turned_like_neighbors};
use crate::plane::{Plane, cut_along};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{Kept, Selection};
use modeling_types::{Operation, OperationError};
use std::collections::HashSet;

/// Cuts what is selected along a plane, and takes one side away if the user wants it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.bisect")]
pub struct Bisect {
    /// A point of the plane, in the mesh.
    pub point: Vec3,
    /// The direction that the plane looks to. Its length does not matter.
    pub normal: Vec3,
    /// Closes the shape where a side is taken away.
    pub fills: bool,
    /// Takes away what is behind the plane.
    pub clears_behind: bool,
    /// Takes away what is in front of it.
    pub clears_front: bool,
    /// Vertices closer than this to the plane are on it, in meters: they are not cut again.
    pub closer_than: f32,
}

impl Default for Bisect {
    fn default() -> Self {
        Self {
            point: Vec3::ZERO,
            normal: Vec3::Y,
            fills: false,
            clears_behind: false,
            clears_front: false,
            closer_than: 0.0001,
        }
    }
}

impl Operation for Bisect {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let normal = self.normal.try_normalize();
        let normal = normal.ok_or_else(|| OperationError::new("the plane looks nowhere"))?;
        if !self.point.is_finite() {
            return Err(OperationError::new("the point is not a number"));
        }
        let plane = Plane {
            normal,
            offset: self.point.dot(normal),
            near: self.closer_than.max(0.0),
        };
        let cut = cut_along(mesh, &selection, plane).mesh;
        let near = plane.near.max(cut_error(mesh));
        let plane = Plane { near, ..plane };
        let mesh = self.kept(&cut, plane);
        let on_plane = |vertex: u32| plane.away(mesh.position(vertex)) == 0.0;
        let was_selected = Selection::of(&mesh).vertices;
        let line = Selection::of_edges(&mesh, |edge| {
            let ends = mesh.edges()[edge as usize];
            let is_cut = |end: u32| was_selected[end as usize] && on_plane(end);
            ends.into_iter().all(is_cut)
        });
        match (
            line.edges.contains(&true),
            self.clears_behind || self.clears_front,
        ) {
            (false, false) => Err(OperationError::new("the plane does not go through it")),
            _ if self.fills => Ok(filled(&mesh, &line)),
            _ => Ok(with_selection(mesh, &line)),
        }
    }
}

impl Bisect {
    /// The mesh without what is selected on the sides that leave.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh, where nothing goes through the plane.
    /// * `plane` - The plane.
    fn kept(&self, mesh: &EditMesh, plane: Plane) -> EditMesh {
        let selection = Selection::of(mesh);
        let leaves = |vertices: &mut dyn Iterator<Item = u32>| {
            let away = vertices.map(|vertex| plane.away(mesh.position(vertex)));
            let farthest = away.max_by(|a, b| a.abs().total_cmp(&b.abs()));
            farthest.is_some_and(|away| {
                (self.clears_front && away > 0.0) || (self.clears_behind && away < 0.0)
            })
        };
        let vertices = (0..).zip(&selection.vertices);
        let edges = mesh.edges().iter().zip(&selection.edges);
        let faces = mesh.faces().zip(&selection.faces);
        let kept = Kept {
            vertices: vertices
                .map(|(vertex, takes)| !takes || !leaves(&mut [vertex].into_iter()))
                .collect(),
            edges: edges
                .map(|(ends, takes)| !takes || !leaves(&mut ends.iter().copied()))
                .collect(),
            faces: faces
                .map(|(face, takes)| !takes || !leaves(&mut face.vertices()))
                .collect(),
        };
        kept.with_needs(mesh).of(mesh)
    }
}

/// How far from the plane a cut can be, because numbers are rounded.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn cut_error(mesh: &EditMesh) -> f32 {
    let places = mesh
        .positions()
        .iter()
        .map(|place| place.abs().max_element());
    places.fold(0.0, f32::max) * 1e-6
}

/// The mesh with a face in each closed line of the cut that has nothing on one side.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `line` - The edges of the cut.
fn filled(mesh: &EditMesh, line: &Selection) -> EditMesh {
    let topology = Topology::new(mesh);
    let mut builder = MeshBuilder::new(mesh);
    builder.copy_all(|place| place);
    let rings = rings(mesh, &topology, line).into_iter();
    let rings = rings.filter(|ring| !is_face(mesh, &topology, ring));
    for ring in rings {
        let around: HashSet<_> = ring.iter().copied().collect();
        let corner = |vertex: u32| {
            let corners = topology.vertex_corners(vertex).iter().copied();
            let mut beside = corners.filter(|corner| {
                let face = mesh.face(topology.corner_face(*corner));
                face.vertices().filter(|it| around.contains(it)).count() > 1
            });
            beside.next().map_or(Mix::nothing(), Mix::copy)
        };
        let face = topology.vertex_faces(ring[0]).next();
        let ring = turned_like_neighbors(mesh, &topology, ring).into_iter();
        let corners: Vec<_> = ring.map(|vertex| (vertex, corner(vertex))).collect();
        builder.face(corners, face.map_or(Mix::nothing(), Mix::copy));
    }
    let count = mesh.count(Domain::Edge);
    let mesh = builder.finish();
    let selection = Selection::of_edges(&mesh, |edge| {
        (edge as usize) < count && line.edges[edge as usize]
    });
    with_selection(mesh, &selection)
}
