use crate::validate::{check_accessor, check_weights};
use crate::{FileContent, meshes};
use glam::{Affine3A, Mat4};
use gltf::accessor::{DataType, Dimensions};
use gltf::{Primitive, Semantic, Skin};
use import_types::{ImportError, ImportedAsset, ImportedModel};
use scene_types::Mesh;
use skeleton_types::{Influence, Influences, Skeleton, SkeletonBone};
use std::collections::BTreeSet;

/// Each skin becomes a skeleton. One that cannot be read is left out, with a warning.
/// What pulls the vertices is read with the meshes, see [`influences`].
///
/// # Arguments
///
/// * `model` - Where to add the skeletons.
/// * `content` - The file.
pub fn import(model: &mut ImportedModel, content: &FileContent) {
    for skin in content.document.skins() {
        match read_skeleton(&skin, content) {
            Ok(skeleton) => {
                let name = &content.names.skins[skin.index()];
                model.assets.push(ImportedAsset::new(name, skeleton));
            }
            Err(error) => model.warn(format!("skin {}: {error}", skin.index())),
        }
    }
}

/// Nodes that skins or animations use.
///
/// # Arguments
///
/// * `content` - The file.
pub fn bones(content: &FileContent) -> BTreeSet<usize> {
    let joints = content.document.skins();
    let joints = joints.flat_map(|skin| skin.joints().map(|node| node.index()));
    let clips = content.document.animations();
    let moved = clips.flat_map(|clip| clip.channels().map(|it| it.target().node().index()));
    joints.chain(moved).collect()
}

/// The bones of a skin, and where the mesh is for each of them.
///
/// # Arguments
///
/// * `skin` - The skin.
/// * `content` - The file.
fn read_skeleton(skin: &Skin, content: &FileContent) -> Result<Skeleton, ImportError> {
    let mut matrices = Vec::new();
    if let Some(accessor) = skin.inverse_bind_matrices() {
        let is_expected =
            accessor.data_type() == DataType::F32 && accessor.dimensions() == Dimensions::Mat4;
        check_accessor(&accessor, is_expected)?;
        let reader = skin.reader(|buffer| Some(&content.buffers[buffer.index()]));
        let all = reader.read_inverse_bind_matrices().into_iter().flatten();
        matrices.extend(all.take(skin.joints().len()));
        if matrices.len() < skin.joints().len() {
            return Err(ImportError::new("some bones have no matrix"));
        }
    }
    let mut matrices = matrices.into_iter();
    let bones = skin.joints().map(|node| {
        let matrix = matrices.next().map(|it| Mat4::from_cols_array_2d(&it));
        SkeletonBone {
            name: content.names.bones[node.index()].clone(),
            from_mesh: matrix.map_or(Affine3A::IDENTITY, Affine3A::from_mat4),
        }
    });
    Ok(Skeleton {
        bones: bones.collect(),
    })
}

/// What pulls the vertices of a primitive. `None` if nothing does.
///
/// # Arguments
///
/// * `primitive` - The primitive.
/// * `content` - The file.
/// * `mesh` - The mesh made from the primitive.
/// * `corners` - The vertex of the file that each one of the mesh comes from, if they are not the same.
///
/// # Errors
///
/// Fails if the bones or the weights are not of the expected type or are out of their
/// buffer, or if some vertices have none.
pub fn influences(
    primitive: &Primitive,
    content: &FileContent,
    mesh: &Mesh,
    corners: Option<&[u32]>,
) -> Result<Option<Influences>, ImportError> {
    let positions = primitive.get(&Semantic::Positions);
    let count = positions.map_or(0, |it| it.count());
    let reader = primitive.reader(|buffer| Some(&content.buffers[buffer.index()]));
    let mut pulls: Vec<Vec<(u32, f32)>> = Vec::new();
    for set in 0.. {
        if !check_weights(primitive, set, count)? {
            break;
        }
        let (Some(joints), Some(weights)) = (reader.read_joints(set), reader.read_weights(set))
        else {
            break;
        };
        let all = joints.into_u16().zip(weights.into_f32());
        for (vertex, (joints, weights)) in all.enumerate() {
            if pulls.len() <= vertex {
                pulls.push(Vec::new());
            }
            pulls[vertex].extend(joints.map(u32::from).into_iter().zip(weights));
        }
    }
    if pulls.is_empty() {
        return Ok(None);
    }
    let all = pulls.into_iter().map(Influence::new);
    let all: Vec<_> = all.collect();
    let all = match corners {
        Some(corners) => corners
            .iter()
            .map(|corner| all.get(*corner as usize).copied().unwrap_or_default())
            .collect(),
        None => all,
    };
    let influences = Influences::new(mesh, all);
    influences
        .map(Some)
        .map_err(|error| ImportError::new(error.to_string()))
}

/// The asset for a primitive, which has the name of its mesh.
///
/// # Arguments
///
/// * `content` - The file.
/// * `mesh` - The mesh where the primitive is.
/// * `primitive` - The primitive.
/// * `influences` - What pulls its vertices.
pub fn asset(
    content: &FileContent,
    mesh: &gltf::Mesh,
    primitive: &Primitive,
    influences: Influences,
) -> ImportedAsset {
    ImportedAsset::new(meshes::name(content, mesh, primitive), influences)
}
