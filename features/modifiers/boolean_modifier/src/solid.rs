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
        let one = volume(mesh, 0..first, "the mesh")?;
        let other = volume(mesh, first..faces, "the other mesh")?;
        let result = one.boolean_with_engine(&other, operation, BooleanEngine::Auto);
        match result.status() {
            Error::NoError => Ok(pieces(&result.get_mesh_gl64(-1))),
            error => Err(ModifierError::new(format!("no result: {error:?}"))),
        }
    });
    result.unwrap_or_else(|_| Err(ModifierError::new("these meshes cannot be combined")))
}

/// Reads the volume inside of some faces.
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
fn volume(mesh: &EditMesh, faces: Range<u32>, name: &str) -> Result<Manifold, ModifierError> {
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
    let volume = Manifold::from_mesh_gl64_robust(&content);
    match volume.status() {
        Error::NoError => Ok(volume),
        _ => Err(ModifierError::new(format!(
            "{name} has a hole in its surface"
        ))),
    }
}

/// Reads a result. Vertices that are only apart for the attributes of the library are joined.
///
/// # Arguments
///
/// * `mesh` - What the library gave.
fn pieces(mesh: &MeshGL64) -> Pieces {
    let merged = mesh.merge_from_vert.iter().zip(&mesh.merge_to_vert);
    let merged: HashMap<_, _> = merged.collect();
    let vertex = |index: usize| {
        let vertex = &mesh.tri_verts[index];
        **merged.get(vertex).unwrap_or(&vertex) as u32
    };
    let triangles = mesh.face_id.iter().enumerate().map(|(index, face)| Piece {
        vertices: [0, 1, 2].map(|side| vertex(3 * index + side)),
        face: *face as u32,
    });
    Pieces {
        positions: (0..mesh.num_vert())
            .map(|vertex| DVec3::from_array(mesh.get_vert_pos(vertex)))
            .collect(),
        triangles: triangles.collect(),
    }
}
