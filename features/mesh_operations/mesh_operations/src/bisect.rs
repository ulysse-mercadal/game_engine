use crate::common::{selected, with_selection};
use crate::fill::{is_face, rings_of, turned_like_neighbors};
use crate::knife::sight::Sight;
use crate::patchwork::Around;
use crate::plane::{Plane, cut_along, without_side};
use crate::slice::{Lines, slice};
use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{FlatFace, MeshRays, Selection, in_parallel};
use modeling_types::{Operation, OperationError};
use std::collections::HashSet;

/// Where the user looks at a mesh from.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
pub struct SeenFrom {
    /// The place of the eye, in the mesh. Without it, the user looks along `direction` everywhere.
    pub eye: Option<Vec3>,
    /// Where they look, without `eye`.
    pub direction: Vec3,
}

/// Cuts what is selected along a plane, and takes one side away if the user wants it.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.bisect")]
pub struct Bisect {
    /// A point of the plane, in the mesh.
    pub point: Vec3,
    /// The direction that the plane looks to. Its length does not matter.
    pub normal: Vec3,
    /// Fills the shape where it is cut.
    pub fills: bool,
    /// Takes away what is behind the plane.
    pub clears_behind: bool,
    /// Takes away what is in front of it.
    pub clears_front: bool,
    /// Where the user looks from: what is hidden behind the first surface is not cut. Everything is cut without it.
    pub seen_from: Option<SeenFrom>,
    /// Also cuts what is hidden there. It always is when the cut is filled, or when a side is taken away.
    pub cuts_through: bool,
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
            seen_from: None,
            cuts_through: false,
            closer_than: 0.0001,
        }
    }
}

impl Operation for Bisect {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        selected(mesh)?;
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
        let is_whole = self.cuts_through || self.fills || self.clears_behind || self.clears_front;
        let seen = match self.seen_from.filter(|_| !is_whole) {
            Some(from) => {
                let sight = Sight::new(from.eye, from.direction);
                let nowhere = || OperationError::new("there is no direction to look to");
                Some(seen_along(mesh, plane, sight.ok_or_else(nowhere)?))
            }
            None => None,
        };
        let mesh = seen.as_ref().unwrap_or(mesh);
        let cut = cut_along(mesh, &Selection::of(mesh), plane).mesh;
        let near = plane.near.max(cut_error(mesh));
        let plane = Plane { near, ..plane };
        let away = |vertex: u32| plane.away(cut.position(vertex));
        let mesh = without_side(&cut, away, |away| {
            (self.clears_front && away > 0.0) || (self.clears_behind && away < 0.0)
        });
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

/// The mesh where only what the user sees along a plane is still selected.
///
/// # Arguments
///
/// * `mesh` - The mesh, with what they selected.
/// * `plane` - The plane.
/// * `sight` - How they see the mesh.
fn seen_along(mesh: &EditMesh, plane: Plane, sight: Sight) -> EditMesh {
    let selection = Selection::of(mesh);
    let rays = MeshRays::new(mesh);
    let topology = Topology::new(mesh);
    let faces = in_parallel(selection.faces.len(), |face| {
        let index = face as u32;
        let is_seen = |line: &[Vec3; 2]| {
            sight.is_across(mesh.face_normal(index), line[0])
                && sight.sees_line(&rays, index, *line)
        };
        selection.faces[face] && lines_across(mesh, plane, index).iter().any(is_seen)
    });
    let edges = (0..).zip(&selection.edges).map(|(edge, is_selected)| {
        let is_wire = topology.edge_corners(edge).is_empty();
        let mut around = topology.edge_faces(edge);
        *is_selected && (is_wire || around.any(|face| faces[face as usize]))
    });
    let edges: Vec<_> = edges.collect();
    let vertices = (0..mesh.count(Domain::Vertex) as u32).map(|vertex| {
        let mut around = topology.vertex_edges(vertex).iter();
        around.any(|edge| edges[*edge as usize])
    });
    let seen = Selection {
        vertices: vertices.collect(),
        edges,
        faces,
    };
    with_selection(mesh.clone(), &seen)
}

/// The lines where a face meets a plane. A face that is not convex can have several ones.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `plane` - The plane.
/// * `face` - The face.
fn lines_across(mesh: &EditMesh, plane: Plane, face: u32) -> Vec<[Vec3; 2]> {
    let along = plane.normal.cross(mesh.face_normal(face));
    let far = |place: &Vec3| place.dot(along);
    let around = mesh.face(face);
    let places = around.edges().filter_map(|edge| {
        let ends = mesh.edges()[edge as usize].map(|end| mesh.position(end));
        let [a, b] = ends.map(|end| plane.away(end));
        (a * b <= 0.0 && a != b).then(|| ends[0].lerp(ends[1], a / (a - b)))
    });
    let mut places: Vec<_> = places.collect();
    places.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let mut lines: Vec<_> = places.windows(2).map(|ends| [ends[0], ends[1]]).collect();
    if lines.len() > 1 {
        let corners: Vec<_> = around.vertices().map(|it| mesh.position(it)).collect();
        let flat = FlatFace::new(&corners);
        lines.retain(|[from, to]| flat.contains(flat.flatten(from.midpoint(*to))));
    }
    lines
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

/// The mesh with a face in each closed line of the cut. Lines that are inside of another one are holes
/// in its face, and those inside of a hole have their own face again.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `line` - The edges of the cut.
fn filled(mesh: &EditMesh, line: &Selection) -> EditMesh {
    let topology = Topology::new(mesh);
    let mut builder = MeshBuilder::new(mesh);
    builder.copy_all(|place| place);
    let rings = rings_of(mesh, line.elements(Domain::Edge));
    let flat: Vec<_> = rings.iter().map(|ring| flat_ring(mesh, ring)).collect();
    let is_inside = |ring: usize, other: usize| {
        let start = mesh.position(rings[ring][0]);
        ring != other && flat[other].contains(flat[other].flatten(start))
    };
    let around = |ring: usize| (0..rings.len()).filter(move |other| is_inside(ring, *other));
    let depth: Vec<_> = (0..rings.len()).map(|ring| around(ring).count()).collect();
    for ring in (0..rings.len()).filter(|ring| depth[*ring].is_multiple_of(2)) {
        let holes = 0..rings.len();
        let holes = holes.filter(|hole| depth[*hole] == depth[ring] + 1 && is_inside(*hole, ring));
        let holes: Vec<_> = holes.map(|hole| &*rings[hole]).collect();
        let is_there = holes.is_empty() && is_face(mesh, &topology, &rings[ring]);
        if !is_there {
            let ring = turned_like_neighbors(mesh, &topology, rings[ring].clone());
            add_face(mesh, &topology, &mut builder, &ring, &holes);
        }
    }
    let count = mesh.count(Domain::Edge);
    let mesh = builder.finish();
    let selection = Selection::of_edges(&mesh, |edge| {
        (edge as usize) < count && line.edges[edge as usize]
    });
    with_selection(mesh, &selection)
}

/// Adds a face that can have holes. It is then in several parts, or with a link to each hole.
///
/// # Arguments
///
/// * `mesh` - The mesh that is copied.
/// * `topology` - The topology of `mesh`.
/// * `builder` - What gets the face.
/// * `ring` - The vertices around the face.
/// * `holes` - Those around each hole.
fn add_face(
    mesh: &EditMesh,
    topology: &Topology,
    builder: &mut MeshBuilder,
    ring: &[u32],
    holes: &[&[u32]],
) {
    let on_line: HashSet<_> = holes.iter().copied().chain([ring]).flatten().collect();
    let corner = |vertex: u32| {
        let corners = topology.vertex_corners(vertex).iter().copied();
        let mut beside = corners.filter(|corner| {
            let face = mesh.face(topology.corner_face(*corner));
            face.vertices().filter(|it| on_line.contains(it)).count() > 1
        });
        beside.next().map_or(Mix::nothing(), Mix::copy)
    };
    let mut lines = Lines::default();
    for hole in holes {
        let sides = hole.iter().zip(hole.iter().cycle().skip(1));
        sides.for_each(|(a, b)| lines.add([*a, *b]));
    }
    let flat = flat_ring(mesh, ring);
    let around = ring.iter().map(|vertex| (*vertex, corner(*vertex)));
    let place = |vertex: u32| flat.flatten(mesh.position(vertex));
    let of_hole = |part: &Around| holes.iter().any(|hole| is_ring(part, hole));
    let parts = slice(&flat, around.collect(), lines, place).into_iter();
    let face = topology.vertex_faces(ring[0]).next();
    for part in parts.filter(|part| !of_hole(part)) {
        let corners = part.into_iter().map(|(vertex, _)| (vertex, corner(vertex)));
        builder.face(corners, face.map_or(Mix::nothing(), Mix::copy));
    }
}

/// Whether a part of a face is the inside of a hole.
///
/// # Arguments
///
/// * `part` - The corners of the part.
/// * `hole` - The vertices around the hole.
fn is_ring(part: &Around, hole: &[u32]) -> bool {
    part.len() == hole.len() && part.iter().all(|(vertex, _)| hole.contains(vertex))
}

/// A closed line, as it is seen from its front.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `ring` - The vertices of the line.
fn flat_ring(mesh: &EditMesh, ring: &[u32]) -> FlatFace {
    let points = ring.iter().map(|vertex| mesh.position(*vertex));
    FlatFace::new(&points.collect::<Vec<_>>())
}
