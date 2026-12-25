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

/// Reads the main scene of the file, from the top of its tree.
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
    while let Some((node, parent, depth)) = waiting.pop() {
        if depth > MAX_DEPTH {
            return Err(ImportError::new("the tree of its nodes is too deep"));
        }
        // Going on could take forever.
        if std::mem::replace(&mut is_done[node.index()], true) {
            let message = format!("the node {} has several parents", node.index());
            return Err(ImportError::new(message));
        }
        let converted = convert(model, content, &node, parent, &bones);
        let index = model.nodes.len();
        model.nodes.push(converted);
        waiting.extend(node.children().map(|child| (child, Some(index), depth + 1)));
    }
    Ok(())
}

fn convert(
    model: &mut ImportedModel,
    content: &FileContent,
    node: &Node,
    parent: Option<usize>,
    bones: &BTreeSet<usize>,
) -> ImportedNode {
    let camera = node.camera().and_then(|it| convert_camera(model, &it));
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

fn find_skin(content: &FileContent, node: &Node) -> Vec<ImportedComponent> {
    let skin = node.skin().map(|skin| {
        let skeleton = content.names.skins[skin.index()].clone();
        ImportedComponent::new(Skin { skeleton })
    });
    skin.into_iter().collect()
}

fn convert_transform(model: &mut ImportedModel, node: &Node) -> Transform {
    let (translation, rotation, scale) = node.transform().decomposed();
    let rotation = Quat::from_array(rotation);
    // A matrix that flattens the node has no rotation, and dividing by 0 gives NaN.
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

fn convert_camera(model: &mut ImportedModel, camera: &gltf::Camera) -> Option<Camera> {
    match camera.projection() {
        Projection::Perspective(lens) => Some(Camera {
            field_of_view: lens.yfov(),
            near: lens.znear(),
            // The game keeps its own camera if it has one.
            priority: -1,
            ..Camera::default()
        }),
        Projection::Orthographic(_) => {
            model.warn("cameras without perspective are ignored");
            None
        }
    }
}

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
fn visible_range(candela: f32) -> f32 {
    (candela / 0.01).sqrt()
}
