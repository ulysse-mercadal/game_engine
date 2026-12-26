use crate::validate::{check_primitive, check_vertices};
use crate::{FileContent, skins};
use glam::Vec3;
use gltf::Primitive;
use gltf::mesh::Mode;
use import_types::{ImportError, ImportedModel};
use scene_types::{Mesh, Vertex, color_of};

/// Each primitive becomes a mesh, because it has its own material.
///
/// # Arguments
///
/// * `model` - Where to add the meshes.
/// * `content` - The file.
pub fn import(model: &mut ImportedModel, content: &FileContent) {
    if let Err(error) = check_vertices(&content.document) {
        return model.warn(error.to_string());
    }
    for mesh in content.document.meshes() {
        for primitive in mesh.primitives() {
            warn_about_ignored(model, &primitive);
            if let Err(error) = add_primitive(model, content, &mesh, &primitive) {
                model.warn(format!("mesh {}: {error}", mesh.index()));
            }
        }
    }
}

/// Adds the mesh of a primitive, and what makes bones pull it. If only the latter is wrong, the
/// mesh is there without it.
///
/// # Arguments
///
/// * `model` - Where to add the mesh.
/// * `content` - The file.
/// * `mesh` - The mesh of the file.
/// * `primitive` - The primitive.
fn add_primitive(
    model: &mut ImportedModel,
    content: &FileContent,
    mesh: &gltf::Mesh,
    primitive: &Primitive,
) -> Result<(), ImportError> {
    let (converted, corners) = convert(primitive, &content.buffers)?;
    let influences = skins::influences(primitive, content, &converted, corners.as_deref());
    model
        .meshes
        .push((name(content, mesh, primitive), converted));
    if let Some(influences) = influences? {
        let asset = skins::asset(content, mesh, primitive, influences);
        model.assets.push(asset);
    }
    Ok(())
}

/// Name of the asset of a primitive.
///
/// # Arguments
///
/// * `content` - The file.
/// * `mesh` - The mesh where it is.
/// * `primitive` - The primitive.
pub fn name(content: &FileContent, mesh: &gltf::Mesh, primitive: &Primitive) -> String {
    let name = &content.names.meshes[mesh.index()];
    format!("{name}/{}", primitive.index())
}

/// Warns about what the file has for a primitive and the engine ignores. Tangents are
/// not in the list: the shader finds them by itself.
///
/// # Arguments
///
/// * `model` - Where to add the warnings.
/// * `primitive` - The primitive.
fn warn_about_ignored(model: &mut ImportedModel, primitive: &Primitive) {
    if primitive.morph_targets().len() > 0 {
        model.warn("morph targets are ignored");
    }
}

/// Reads the mesh of a primitive. Also gives the vertex of the file of each one, if
/// they changed.
///
/// # Arguments
///
/// * `primitive` - The primitive.
/// * `buffers` - The data of the file.
fn convert(
    primitive: &Primitive,
    buffers: &[Vec<u8>],
) -> Result<(Mesh, Option<Vec<u32>>), ImportError> {
    check_primitive(primitive)?;
    let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
    let positions = reader.read_positions();
    let positions = positions.ok_or_else(|| ImportError::new("it has no position"))?;
    let normals = reader.read_normals();
    let has_normals = normals.is_some();
    let mut normals = normals.into_iter().flatten();
    let uvs = reader.read_tex_coords(0).map(|uvs| uvs.into_f32());
    let mut uvs = uvs.into_iter().flatten();
    let colors = reader.read_colors(0).map(|colors| colors.into_rgb_f32());
    let mut colors = colors.into_iter().flatten().map(|light| {
        let [red, green, blue] = color_of(light.into());
        [red, green, blue, u8::MAX]
    });
    let vertices = positions.map(|position| Vertex {
        position,
        normal: normals.next().unwrap_or_default(),
        uv: uvs.next().unwrap_or_default(),
        color: colors.next().unwrap_or(Vertex::WHITE),
    });
    let mut vertices: Vec<_> = vertices.collect();
    let indices = reader.read_indices();
    let indices = match indices {
        Some(indices) => indices.into_u32().collect(),
        None => (0..vertices.len() as u32).collect(),
    };
    let mut indices = triangles(primitive.mode(), indices)?;
    let mut corners = None;
    if !has_normals {
        let flat = flatten(&vertices, &indices)?;
        corners = Some(std::mem::replace(&mut indices, flat.1));
        vertices = flat.0;
    }
    let mesh = Mesh::new(vertices, indices);
    let mesh = mesh.map_err(|error| ImportError::new(error.to_string()))?;
    Ok((mesh, corners))
}

/// Indices of separate triangles. In a strip, every other triangle is turned the other
/// way.
///
/// # Arguments
///
/// * `mode` - How the file links the vertices.
/// * `indices` - The indices of the file.
fn triangles(mode: Mode, indices: Vec<u32>) -> Result<Vec<u32>, ImportError> {
    let last = indices.len().saturating_sub(2);
    match mode {
        Mode::Triangles => Ok(indices),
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
///
/// # Arguments
///
/// * `vertices` - The vertices.
/// * `indices` - Three of them for each triangle.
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
