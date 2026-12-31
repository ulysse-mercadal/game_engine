use crate::validate::check_camera;
use crate::{FileContent, materials, meshes, skins};
use glam::{Quat, Vec3};
use gltf::Node;
use gltf::camera::Projection;
use gltf::khr_lights_punctual::Kind;
use import_types::{ImportError, ImportedComponent, ImportedLight, ImportedModel, ImportedNode};
use light_types::{DirectionalLight, PointLight};
use scene_types::{Camera, MeshInstance, Transform};
use skeleton_types::{Bone, Skin};
use std::collections::BTreeSet;

/// How many nodes can be below each other. The name that identifies an object has those of all
/// its parents, so a deeper tree could take all the memory.
const MAX_DEPTH: usize = 1000;

/// Reads the main scene of the file, from the top of its tree. The nodes keep the order of the file,
/// each one before those below it. A node that comes twice
/// is an error, because going on could take forever.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `content` - The file.
///
/// # Errors
///
/// Fails if a node has several parents, or if the tree is too deep.
pub fn import(model: &mut ImportedModel, content: &FileContent) -> Result<(), ImportError> {
    let document = &content.document;
    let scene = document.default_scene();
    let Some(scene) = scene.or_else(|| document.scenes().next()) else {
        model.warn("the file has no scene");
        return Ok(());
    };
    let bones = skins::bones(content);
    let mut is_done = vec![false; document.nodes().len()];
    let mut waiting: Vec<_> = scene.nodes().map(|node| (node, None, 1)).collect();
    waiting.reverse();
    while let Some((node, parent, depth)) = waiting.pop() {
        if depth > MAX_DEPTH {
            return Err(ImportError::new("the tree of its nodes is too deep"));
        }
        if std::mem::replace(&mut is_done[node.index()], true) {
            let message = format!("the node {} has several parents", node.index());
            return Err(ImportError::new(message));
        }
        let converted = convert(model, content, &node, parent, &bones);
        let index = model.nodes.len();
        model.nodes.push(converted);
        let children = node.children().map(|child| (child, Some(index), depth + 1));
        let children: Vec<_> = children.collect();
        waiting.extend(children.into_iter().rev());
    }
    Ok(())
}

/// Reads a node. What the engine does not know is a warning.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `content` - The file.
/// * `node` - The node.
/// * `parent` - Place of its parent in the model.
/// * `bones` - Nodes that skins or animations use.
fn convert(
    model: &mut ImportedModel,
    content: &FileContent,
    node: &Node,
    parent: Option<usize>,
    bones: &BTreeSet<usize>,
) -> ImportedNode {
    let camera = node
        .camera()
        .and_then(|it| convert_camera(model, content, &it));
    let light = node.light().and_then(|it| convert_light(model, &it));
    let name = node.name().map(str::to_owned);
    ImportedNode {
        name: name.unwrap_or_else(|| format!("Node {}", node.index())),
        parent,
        transform: convert_transform(model, node),
        meshes: find_meshes(content, node),
        camera,
        light,
        components: find_bone(content, node, bones),
        mesh_components: find_skin(content, node),
    }
}

/// The bone of a node, if it is one.
///
/// # Arguments
///
/// * `content` - The file.
/// * `node` - The node.
/// * `bones` - Nodes that skins or animations use.
fn find_bone(
    content: &FileContent,
    node: &Node,
    bones: &BTreeSet<usize>,
) -> Vec<ImportedComponent> {
    let bone = bones.contains(&node.index()).then(|| {
        let name = content.names.bones[node.index()].clone();
        ImportedComponent::new(Bone { name })
    });
    bone.into_iter().collect()
}

/// What makes bones pull the meshes of a node, if something does.
///
/// # Arguments
///
/// * `content` - The file.
/// * `node` - The node.
fn find_skin(content: &FileContent, node: &Node) -> Vec<ImportedComponent> {
    let skin = node.skin().map(|skin| {
        let skeleton = content.names.skins[skin.index()].clone();
        ImportedComponent::new(Skin { skeleton })
    });
    skin.into_iter().collect()
}

/// The place of a node. A matrix that flattens the node has no rotation, and dividing
/// by its length, 0, would give NaN: the node is then not turned, with a warning.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `node` - The node.
fn convert_transform(model: &mut ImportedModel, node: &Node) -> Transform {
    let (translation, rotation, scale) = node.transform().decomposed();
    let rotation = Quat::from_array(rotation);
    let length = rotation.length();
    let has_rotation = length.is_finite() && length > 0.0;
    if !has_rotation {
        model.warn(format!("the rotation of the node {} is lost", node.index()));
    }
    Transform {
        translation: translation.into(),
        rotation: if has_rotation {
            rotation / length
        } else {
            Quat::IDENTITY
        },
        scale: scale.into(),
    }
}

/// The meshes of a node, one for each primitive.
///
/// # Arguments
///
/// * `content` - The file.
/// * `node` - The node.
fn find_meshes(content: &FileContent, node: &Node) -> Vec<MeshInstance> {
    let Some(mesh) = node.mesh() else {
        return Vec::new();
    };
    let instances = mesh.primitives().map(|primitive| MeshInstance {
        mesh: meshes::name(content, &mesh, &primitive),
        material: materials::name(content, &primitive.material()).to_owned(),
    });
    instances.collect()
}

/// The camera of a node. `None` if it has no perspective or is broken. The game keeps its own camera
/// if it has one, because this one comes after it.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `content` - The file.
/// * `camera` - The camera.
fn convert_camera(
    model: &mut ImportedModel,
    content: &FileContent,
    camera: &gltf::Camera,
) -> Option<Camera> {
    let index = camera.index();
    if let Err(error) = check_camera(&content.document.as_json().cameras[index]) {
        model.warn(format!("camera {index}: {error}"));
        return None;
    }
    match camera.projection() {
        Projection::Perspective(lens) => Some(Camera {
            field_of_view: lens.yfov(),
            near: lens.znear(),
            priority: -1,
            ..Camera::default()
        }),
        Projection::Orthographic(_) => {
            model.warn("cameras without perspective are ignored");
            None
        }
    }
}

/// The light of a node. `None` if it is of a kind that the engine does not have.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `light` - The light.
fn convert_light(
    model: &mut ImportedModel,
    light: &gltf::khr_lights_punctual::Light,
) -> Option<ImportedLight> {
    let color = Vec3::from(light.color());
    let intensity = light.intensity();
    match light.kind() {
        Kind::Directional => Some(ImportedLight::Directional(DirectionalLight {
            color,
            illuminance: intensity,
            ..DirectionalLight::default()
        })),
        Kind::Point => Some(ImportedLight::Point(PointLight {
            color,
            intensity: PointLight::lumens(intensity),
            range: light.range().unwrap_or_else(|| visible_range(intensity)),
            ..PointLight::default()
        })),
        Kind::Spot { .. } => {
            model.warn("spot lights are ignored");
            None
        }
    }
}

/// Distance from which a light gives less than a hundredth of a lux.
///
/// # Arguments
///
/// * `candela` - Intensity of the light.
fn visible_range(candela: f32) -> f32 {
    (candela / 0.01).sqrt()
}
