use crate::{materials, meshes};
use glam::{Quat, Vec3};
use gltf::camera::Projection;
use gltf::khr_lights_punctual::Kind;
use gltf::{Document, Node};
use import_types::{ImportedLight, ImportedModel, ImportedNode};
use light_types::{DirectionalLight, PointLight};
use scene_types::{Camera, MeshInstance, Transform};

/// Reads the main scene of the file, from the top of its tree.
pub fn import(model: &mut ImportedModel, document: &Document) {
    let scene = document.default_scene();
    let Some(scene) = scene.or_else(|| document.scenes().next()) else {
        model.warn("the file has no scene");
        return;
    };
    let mut waiting: Vec<_> = scene.nodes().map(|node| (node, None)).collect();
    while let Some((node, parent)) = waiting.pop() {
        let converted = convert(model, &node, parent);
        let index = model.nodes.len();
        model.nodes.push(converted);
        waiting.extend(node.children().map(|child| (child, Some(index))));
    }
}

fn convert(model: &mut ImportedModel, node: &Node, parent: Option<usize>) -> ImportedNode {
    let (translation, rotation, scale) = node.transform().decomposed();
    let camera = node.camera().and_then(|it| convert_camera(model, &it));
    let light = node.light().and_then(|it| convert_light(model, &it));
    let name = node.name().map(str::to_owned);
    ImportedNode {
        name: name.unwrap_or_else(|| format!("Node {}", node.index())),
        parent,
        transform: Transform {
            translation: translation.into(),
            rotation: Quat::from_array(rotation).normalize(),
            scale: scale.into(),
        },
        meshes: find_meshes(model, node),
        camera,
        light,
    }
}

fn find_meshes(model: &ImportedModel, node: &Node) -> Vec<MeshInstance> {
    let Some(mesh) = node.mesh() else {
        return Vec::new();
    };
    let instances = mesh.primitives().map(|primitive| MeshInstance {
        mesh: meshes::name(model, &mesh, &primitive),
        material: materials::name(model, &primitive.material()),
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
        })),
        Kind::Point => Some(ImportedLight::Point(PointLight {
            color,
            intensity,
            range: light.range().unwrap_or_else(|| visible_range(intensity)),
        })),
        Kind::Spot { .. } => {
            model.warn("spot lights are ignored");
            None
        }
    }
}

/// Distance from which a light gives less than a hundredth of a lux.
fn visible_range(intensity: f32) -> f32 {
    (intensity / 0.01).sqrt()
}
