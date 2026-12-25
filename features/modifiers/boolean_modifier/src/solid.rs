use crate::Volumes;
use edit_mesh_types::{Domain, EditMesh, triangulate};
use engine_api::ecs::catch_panic;
use glam::DVec3;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::OpType;
use manifold_rust::types::{BooleanEngine, Error, MeshGL64};
use modeling_types::ModifierError;
use std::collections::HashMap;
use std::ops::Range;

/// The surface of a volume, in triangles that share their vertices.
#[derive(Default)]
pub struct Pieces {
    pub positions: Vec<DVec3>,
    pub triangles: Vec<Piece>,
}

/// A triangle that is a part of a face.
pub struct Piece {
    pub vertices: [u32; 3],
    /// The face of the mesh that it comes from.
    pub face: u32,
}

/// Combines the volumes of two parts of a mesh.
///
/// # Arguments
///
/// * `mesh` - The faces of the first volume, then those of the second one.
/// * `first` - How many faces the first volume has.
/// * `operation` - What to keep.
///
/// # Errors
///
/// Fails if one of the volumes is not closed, or if the result cannot be computed.
pub fn combine(mesh: &EditMesh, first: u32, operation: Volumes) -> Result<Pieces, ModifierError> {
    let faces = mesh.count(Domain::Face) as u32;
    let operation = match operation {
        Volumes::Difference => OpType::Subtract,
        Volumes::Union => OpType::Add,
        Volumes::Intersection => OpType::Intersect,
    };
    let result = catch_panic(|| {
        let (one, is_inside_out) = volume(mesh, 0..first, "the mesh")?;
        let (other, _) = volume(mesh, first..faces, "the other mesh")?;
        let result = one.boolean_with_engine(&other, operation, BooleanEngine::Auto);
        match result.status() {
            Error::NoError => Ok(pieces(&result.get_mesh_gl64(-1), is_inside_out)),
            error => Err(ModifierError::new(format!("no result: {error:?}"))),
        }
    });
    result.unwrap_or_else(|_| Err(ModifierError::new("these meshes cannot be combined")))
}

/// Reads the volume inside of some faces, even if they look inside. Also returns whether they
/// do.
///
/// # Arguments
///
/// * `mesh` - The one with the faces.
/// * `faces` - Those around the volume.
/// * `name` - How to call the volume in an error.
///
/// # Errors
///
/// Fails if the faces have a hole.
fn volume(
    mesh: &EditMesh,
    faces: Range<u32>,
    name: &str,
) -> Result<(Manifold, bool), ModifierError> {
    let mut content = MeshGL64 {
        num_prop: 3,
        ..MeshGL64::default()
    };
    let mut known = HashMap::new();
    for face in faces {
        let vertices: Vec<_> = mesh.face(face).vertices().collect();
        let points = vertices.iter().map(|vertex| mesh.position(*vertex));
        for corner in triangulate(&points.collect::<Vec<_>>())
            .into_iter()
            .flatten()
        {
            let next = known.len() as u64;
            let vertex = *known.entry(vertices[corner]).or_insert_with(|| {
                let position = mesh.position(vertices[corner]).as_dvec3();
                content.vert_properties.extend(position.to_array());
                next
            });
            content.tri_verts.push(vertex);
        }
        let triangles = content.tri_verts.len() / 3;
        content.face_id.resize(triangles, face.into());
    }
    let is_inside_out = signed_volume(&content) < 0.0;
    if is_inside_out {
        turn_over(&mut content.tri_verts);
    }
    let volume = Manifold::from_mesh_gl64_robust(&content);
    match volume.status() {
        Error::NoError => Ok((volume, is_inside_out)),
        _ => Err(ModifierError::new(format!(
            "{name} has a hole in its surface"
        ))),
    }
}

/// The volume inside of a closed surface, below 0 if its triangles look inside.
///
/// # Arguments
///
/// * `mesh` - The triangles.
fn signed_volume(mesh: &MeshGL64) -> f64 {
    let place = |vertex: u64| DVec3::from_array(mesh.get_vert_pos(vertex as usize));
    let triangles = mesh.tri_verts.as_chunks::<3>().0.iter();
    let volumes = triangles.map(|vertices| {
        let [a, b, c] = vertices.map(|vertex| place(vertex) - place(mesh.tri_verts[0]));
        a.dot(b.cross(c)) / 6.0
    });
    volumes.sum()
}

/// Makes triangles look to the other side.
///
/// # Arguments
///
/// * `corners` - The vertices of the triangles, three for each.
fn turn_over<T>(corners: &mut [T]) {
    corners.chunks_mut(3).for_each(<[T]>::reverse);
}

/// Reads a result. Vertices that are only apart for the attributes of the library are joined.
///
/// # Arguments
///
/// * `mesh` - What the library gave.
/// * `is_inside_out` - Whether to make the triangles look inside.
fn pieces(mesh: &MeshGL64, is_inside_out: bool) -> Pieces {
    let merged = mesh.merge_from_vert.iter().zip(&mesh.merge_to_vert);
    let merged: HashMap<_, _> = merged.collect();
    let vertex = |index: usize| {
        let vertex = &mesh.tri_verts[index];
        **merged.get(vertex).unwrap_or(&vertex) as u32
    };
    let triangles = mesh.face_id.iter().enumerate().map(|(index, face)| {
        let mut vertices = [0, 1, 2].map(|side| vertex(3 * index + side));
        if is_inside_out {
            turn_over(&mut vertices);
        }
        let face = *face as u32;
        Piece { vertices, face }
    });
    Pieces {
        positions: (0..mesh.num_vert())
            .map(|vertex| DVec3::from_array(mesh.get_vert_pos(vertex)))
            .collect(),
        triangles: triangles.collect(),
    }
}
