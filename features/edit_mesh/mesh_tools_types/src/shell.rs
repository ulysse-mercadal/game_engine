//! Gives a thickness to a surface, or to its edges.

use crate::{inset_point, thickness_directions};
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};

/// How to make a second surface behind the first one.
#[derive(Clone, Copy, Debug)]
pub struct Shell {
    /// From one surface to the other, in meters. Below 0, it grows on the other side, but the
    /// surface stays outside.
    pub thickness: f32,
    /// -1 grows on the inside, 1 on the outside, and 0 on both.
    pub offset: f32,
    /// Closes the space between the two surfaces along the borders.
    pub fills_rim: bool,
}

/// Puts a second surface behind some faces. Other faces that share their vertices follow the first
/// one, which stays where it is if `offset` is -1 and the thickness is above 0.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `shell` - How to make the surface.
/// * `takes` - Tells whether to work on each face. The others stay as they are.
pub fn shell(mesh: &EditMesh, shell: Shell, takes: impl Fn(u32) -> bool) -> EditMesh {
    let topology = Topology::new(mesh);
    let directions = thickness_directions(mesh, &topology, &takes);
    let mut builder = MeshBuilder::new(mesh);
    let [near, far] = [1.0, -1.0]
        .map(|side| shell.thickness * (shell.offset + side * shell.thickness.signum()) / 2.0);
    let is_taken = |vertex: u32| topology.vertex_faces(vertex).any(&takes);
    for (vertex, direction) in (0..).zip(&directions) {
        let distance = if is_taken(vertex) { near } else { 0.0 };
        let place = mesh.position(vertex) + *direction * distance;
        builder.vertex(place, Mix::copy(vertex));
    }
    let far = (0..).zip(&directions).map(|(vertex, direction)| {
        let place = mesh.position(vertex) + *direction * far;
        is_taken(vertex).then(|| builder.vertex(place, Mix::copy(vertex)))
    });
    let far: Vec<_> = far.collect();
    let behind = |vertex: u32| far[vertex as usize].unwrap_or(vertex);
    for (edge, ends) in (0..).zip(mesh.edges()) {
        builder.edge(*ends, Mix::copy(edge));
        if topology.edge_faces(edge).any(&takes) {
            builder.edge(ends.map(behind), Mix::copy(edge));
        }
    }
    for (index, face) in (0..).zip(mesh.faces()) {
        builder.copy_face(index, |vertex| vertex);
        if takes(index) {
            let corners = face.vertices().zip(face.indices()).rev();
            let corners = corners.map(|(vertex, corner)| (behind(vertex), Mix::copy(corner)));
            builder.face(corners, Mix::copy(index));
        }
    }
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        let corners = topology.edge_corners(edge).iter();
        let taken = corners.filter(|corner| takes(topology.corner_face(**corner)));
        let taken: Vec<_> = taken.copied().collect();
        let ([corner], true) = (&taken[..], shell.fills_rim) else {
            continue;
        };
        let next = topology.next(*corner);
        let [a, b] = [*corner, next].map(|corner| mesh.corner_vertex(corner));
        let corners = [
            (b, next),
            (a, *corner),
            (behind(a), *corner),
            (behind(b), next),
        ];
        let corners = corners.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
        builder.face(corners, Mix::copy(topology.corner_face(*corner)));
    }
    builder.finish()
}

/// How to make bars along edges.
#[derive(Clone, Copy, Debug)]
pub struct Bars {
    /// The width of the bars, in meters.
    pub thickness: f32,
    /// Leaves out the faces, to see through.
    pub replaces: bool,
}

/// Puts bars along the edges of some faces.
///
/// New vertices go above and below each vertex, then above and below each corner, inside of its
/// face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `bars` - How to make the bars.
/// * `takes` - Tells whether to work on each face. The others stay as they are.
pub fn bars(mesh: &EditMesh, bars: Bars, takes: impl Fn(u32) -> bool) -> EditMesh {
    let topology = Topology::new(mesh);
    let directions = thickness_directions(mesh, &topology, &takes);
    let half = bars.thickness.abs() / 2.0;
    let mut builder = MeshBuilder::new(mesh);
    copy_faces(&mut builder, &topology, |face| {
        !bars.replaces || !takes(face)
    });
    let mut both = |place, direction, from: &Mix| {
        [half, -half].map(|side| builder.vertex(place + direction * side, from.clone()))
    };
    let outside = (0..).zip(&directions).map(|(vertex, direction)| {
        let is_taken = topology.vertex_faces(vertex).any(&takes);
        is_taken.then(|| both(mesh.position(vertex), *direction, &Mix::copy(vertex)))
    });
    let outside: Vec<_> = outside.collect();
    let inside = (0..mesh.count(Domain::Corner) as u32).map(|corner| {
        let vertex = mesh.corner_vertex(corner);
        takes(topology.corner_face(corner)).then(|| {
            let place = inset_point(mesh, &topology, corner, half);
            both(place, directions[vertex as usize], &Mix::copy(vertex))
        })
    });
    let inside: Vec<_> = inside.collect();
    for corner in 0..mesh.count(Domain::Corner) as u32 {
        let next = topology.next(corner);
        let outer = [corner, next].map(|it| outside[mesh.corner_vertex(it) as usize]);
        let inner = [corner, next].map(|it| inside[it as usize]);
        let ([Some(a), Some(b)], [Some(c), Some(d)]) = (outer, inner) else {
            continue;
        };
        let mut sides = vec![
            [a[0], b[0], d[0], c[0]],
            [b[1], a[1], c[1], d[1]],
            [c[0], d[0], d[1], c[1]],
        ];
        let around = topology.edge_faces(mesh.corner_edge(corner));
        if around.filter(|face| takes(*face)).count() == 1 {
            sides.push([b[0], a[0], a[1], b[1]]);
        }
        for side in sides {
            let corners = side.map(|vertex| (vertex, Mix::copy(corner)));
            builder.face(corners, Mix::copy(topology.corner_face(corner)));
        }
    }
    builder.finish()
}

/// Copies some faces, with their edges and their vertices.
///
/// # Arguments
///
/// * `builder` - Where to add them.
/// * `topology` - The topology of its source.
/// * `keeps` - Tells whether to copy each face.
fn copy_faces(builder: &mut MeshBuilder, topology: &Topology, keeps: impl Fn(u32) -> bool) {
    let mesh = builder.source();
    let all = 0..mesh.count(Domain::Face) as u32;
    let vertices = (0..mesh.count(Domain::Vertex) as u32).map(|vertex| {
        let is_alone = topology.vertex_corners(vertex).is_empty();
        let is_kept = is_alone || topology.vertex_faces(vertex).any(&keeps);
        is_kept.then(|| builder.copy_vertex(vertex))
    });
    let vertices: Vec<_> = vertices.collect();
    for (edge, ends) in (0..).zip(mesh.edges()) {
        let is_alone = topology.edge_corners(edge).is_empty();
        let is_kept = is_alone || topology.edge_faces(edge).any(&keeps);
        if let ([Some(a), Some(b)], true) = (ends.map(|end| vertices[end as usize]), is_kept) {
            builder.edge([a, b], Mix::copy(edge));
        }
    }
    for face in all.filter(|face| keeps(*face)) {
        builder.copy_face(face, |vertex| vertices[vertex as usize].unwrap_or_default());
    }
}
