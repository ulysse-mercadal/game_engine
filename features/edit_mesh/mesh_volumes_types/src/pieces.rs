use crate::solid::{Piece, Pieces};
use crate::sources::Sources;
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, Topology};
use mesh_tools_types::FaceMerger;
use std::collections::HashMap;

/// Makes a mesh of pieces of its faces: each face gets back what is left of it, with its
/// attributes. A vertex where several faces meet is like the first one of them.
///
/// # Arguments
///
/// * `mesh` - Where the pieces come from.
/// * `pieces` - The triangles that are left.
pub fn assemble(mesh: &EditMesh, pieces: &Pieces) -> EditMesh {
    let sources = Sources::new(mesh);
    let mut builder = MeshBuilder::new(mesh);
    let mut vertices = vec![None; pieces.positions.len()];
    let mut faces = Vec::with_capacity(pieces.triangles.len());
    let mut triangles: Vec<_> = pieces.triangles.iter().collect();
    triangles.sort_by_key(|piece| piece.face);
    for piece in triangles {
        let corners = piece.vertices.map(|vertex| {
            let place = pieces.positions[vertex as usize];
            let corners = sources.corners(piece.face, place);
            let vertex = vertices[vertex as usize].get_or_insert_with(|| {
                let parts = corners.parts();
                let parts = parts.map(|(corner, part)| (mesh.corner_vertex(corner), part));
                builder.vertex(place.as_vec3(), Mix::weighted(parts.collect::<Vec<_>>()))
            });
            (*vertex, corners)
        });
        if builder.face(corners, Mix::copy(piece.face)).is_some() {
            faces.push(piece.face);
        }
    }
    for (ends, faces) in borders(&pieces.triangles) {
        let places = ends.map(|end| pieces.positions[end as usize]);
        let ends = ends.map(|end| vertices[end as usize]);
        if let ([Some(a), Some(b)], Some(edge)) = (ends, sources.edge(faces, places)) {
            builder.edge([a, b], Mix::copy(edge));
        }
    }
    join(&builder.finish(), &faces)
}

/// The edges between pieces of two faces, with these faces.
///
/// # Arguments
///
/// * `pieces` - The triangles that are left.
fn borders(pieces: &[Piece]) -> impl Iterator<Item = ([u32; 2], [u32; 2])> {
    let mut sides: HashMap<[u32; 2], [Option<u32>; 2]> = HashMap::new();
    for piece in pieces {
        let [a, b, c] = piece.vertices;
        for [from, to] in [[a, b], [b, c], [c, a]] {
            let faces = sides.entry([from.min(to), from.max(to)]).or_default();
            faces[usize::from(from > to)] = Some(piece.face);
        }
    }
    sides.into_iter().filter_map(|(ends, faces)| {
        let faces = [faces[0]?, faces[1]?];
        (faces[0] != faces[1]).then_some((ends, faces))
    })
}

/// Makes a single face of the triangles that come from the same one.
///
/// # Arguments
///
/// * `triangles` - The mesh.
/// * `faces` - Where each triangle comes from.
fn join(triangles: &EditMesh, faces: &[u32]) -> EditMesh {
    let topology = Topology::new(triangles);
    let mut merger = FaceMerger::new(triangles, &topology);
    let is_inside = |edge: u32| {
        let mut sides = topology.edge_faces(edge).map(|side| faces[side as usize]);
        sides.next() == sides.next()
    };
    for edge in 0..triangles.count(Domain::Edge) as u32 {
        if is_inside(edge) {
            merger.merge(edge, is_inside);
        }
    }
    merger.finish(|_, _, _| false)
}
