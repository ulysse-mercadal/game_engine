use glam::Vec3;
use gltf::mesh::Mode;
use gltf::{Document, Primitive};
use import_types::{ImportError, ImportedModel};
use scene_types::{Mesh, Vertex};

/// Each primitive becomes a mesh, because it has its own material.
pub fn import(model: &mut ImportedModel, document: &Document, buffers: &[Vec<u8>]) {
    for mesh in document.meshes() {
        for primitive in mesh.primitives() {
            let name = name(model, &mesh, &primitive);
            match convert(&primitive, buffers) {
                Ok(mesh) => model.meshes.push((name, mesh)),
                Err(error) => model.warn(format!("mesh {}: {error}", mesh.index())),
            }
        }
    }
}

pub fn name(model: &ImportedModel, mesh: &gltf::Mesh, primitive: &Primitive) -> String {
    model.name(&format!("mesh/{}/{}", mesh.index(), primitive.index()))
}

fn convert(primitive: &Primitive, buffers: &[Vec<u8>]) -> Result<Mesh, ImportError> {
    let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
    let positions = reader.read_positions();
    let positions = positions.ok_or_else(|| ImportError::new("it has no position"))?;
    let normals = reader.read_normals();
    let has_normals = normals.is_some();
    let mut normals = normals.into_iter().flatten();
    let uvs = reader.read_tex_coords(0).map(|uvs| uvs.into_f32());
    let mut uvs = uvs.into_iter().flatten();
    let vertices = positions.map(|position| Vertex {
        position,
        normal: normals.next().unwrap_or_default(),
        uv: uvs.next().unwrap_or_default(),
    });
    let mut vertices: Vec<_> = vertices.collect();
    let indices = reader.read_indices();
    let indices = match indices {
        Some(indices) => indices.into_u32().collect(),
        None => (0..vertices.len() as u32).collect(),
    };
    let mut indices = triangles(primitive.mode(), indices)?;
    if !has_normals {
        (vertices, indices) = flatten(&vertices, &indices)?;
    }
    Mesh::new(vertices, indices).map_err(|error| ImportError::new(error.to_string()))
}

/// Indices of separate triangles.
fn triangles(mode: Mode, indices: Vec<u32>) -> Result<Vec<u32>, ImportError> {
    let last = indices.len().saturating_sub(2);
    match mode {
        Mode::Triangles => Ok(indices),
        // Every other triangle is turned the other way.
        Mode::TriangleStrip => Ok((0..last)
            .flat_map(|i| [i, i + 1 + i % 2, i + 2 - i % 2].map(|i| indices[i]))
            .collect()),
        Mode::TriangleFan => Ok((0..last)
            .flat_map(|i| [indices[i + 1], indices[i + 2], indices[0]])
            .collect()),
        Mode::Points | Mode::Lines | Mode::LineLoop | Mode::LineStrip => {
            Err(ImportError::new("points and lines are not supported"))
        }
    }
}

/// Gives each triangle its own vertices, with the direction it faces as normal.
fn flatten(vertices: &[Vertex], indices: &[u32]) -> Result<(Vec<Vertex>, Vec<u32>), ImportError> {
    let corner = |index: &u32| vertices.get(*index as usize).copied();
    let corners: Option<Vec<_>> = indices.iter().map(corner).collect();
    let mut corners = corners.ok_or_else(|| ImportError::new("it uses missing vertices"))?;
    for triangle in corners.chunks_exact_mut(3) {
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(triangle[i].position));
        let normal = (b - a).cross(c - a).normalize_or_zero().to_array();
        triangle
            .iter_mut()
            .for_each(|corner| corner.normal = normal);
    }
    let indices = (0..corners.len() as u32).collect();
    Ok((corners, indices))
}
