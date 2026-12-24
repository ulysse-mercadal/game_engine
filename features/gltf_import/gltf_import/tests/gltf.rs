//! Reads files made by hand, small enough to know what they must give.

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use engine::Engine;
use engine_api::Extensions;
use glam::Vec3;
use import_types::{ImportError, ImportedLight, ImportedModel, Importers, SourceFile};
use scene_types::{Material, Mesh, Wrap};
use serde_json::{Value, json};

/// Imports a file written in a folder that also has the image `red paint.png`.
fn import(content: &[u8], name: &str) -> Result<ImportedModel, ImportError> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join(name), content).unwrap();
    std::fs::write(folder.path().join("red paint.png"), red_pixel()).unwrap();
    let mut engine = Engine::default();
    let plugins = vec![
        (scene::ENGINE_PLUGIN.create)(),
        (light::ENGINE_PLUGIN.create)(),
        (import::ENGINE_PLUGIN.create)(),
        (gltf_import::ENGINE_PLUGIN.create)(),
    ];
    engine.install(plugins).expect("the plugins start");
    let extensions = engine.world().resource::<Extensions>().unwrap();
    let importer = extensions.get::<Importers>().next().unwrap();
    let file = SourceFile::new(folder.path(), name);
    importer
        .call(|importer| importer.import(&file))
        .expect("the plugin does not panic")
}

fn import_json(content: &Value) -> Result<ImportedModel, ImportError> {
    import(content.to_string().as_bytes(), "test.gltf")
}

fn red_pixel() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    let image = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
    image.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// The corners of a square, counter-clockwise from the bottom left.
fn square() -> Vec<u8> {
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let numbers = corners.iter().flat_map(|[x, y]| [*x, *y, 0.0_f32]);
    numbers.flat_map(f32::to_le_bytes).collect()
}

/// A file with one mesh, drawn as `mode` with these corners of the square.
fn file(mode: u32, corners: &[u8]) -> Value {
    let mut buffer = square();
    buffer.extend(corners);
    let uri = format!(
        "data:application/octet-stream;base64,{}",
        BASE64_STANDARD.encode(&buffer)
    );
    json!({
        "asset": { "version": "2.0" },
        "buffers": [{ "uri": uri, "byteLength": buffer.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": 0, "byteLength": 48 },
            { "buffer": 0, "byteOffset": 48, "byteLength": corners.len() }
        ],
        "accessors": [
            {
                "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3",
                "min": [0, 0, 0], "max": [1, 1, 0]
            },
            {
                "bufferView": 1, "componentType": 5121, "count": corners.len(),
                "type": "SCALAR"
            }
        ],
        "meshes": [{
            "primitives": [{ "attributes": { "POSITION": 0 }, "indices": 1, "mode": mode }]
        }],
        "nodes": [{ "mesh": 0 }],
        "scenes": [{ "nodes": [0] }],
        "scene": 0
    })
}

/// The front of every triangle must be towards +Z, and they must cover the square.
fn assert_square(mesh: &Mesh) {
    let mut area = 0.0;
    for triangle in mesh.indices().chunks(3) {
        let corners = [0, 1, 2].map(|i| mesh.vertices()[triangle[i] as usize]);
        let [a, b, c] = corners.map(|corner| Vec3::from(corner.position));
        let double = (b - a).cross(c - a);
        assert!(double.z > 0.0);
        area += double.z / 2.0;
        for corner in corners {
            assert_eq!(corner.normal, [0.0, 0.0, 1.0]);
        }
    }
    assert_eq!(area, 1.0);
}

#[test]
fn every_way_to_store_triangles_gives_the_same_square() {
    for (mode, corners) in [
        (4, &[0, 1, 2, 0, 2, 3][..]),
        (5, &[0, 1, 3, 2]),
        (6, &[0, 1, 2, 3]),
    ] {
        let model = import_json(&file(mode, corners)).unwrap();
        assert_square(&model.meshes[0].1);
        assert_eq!(model.nodes[0].meshes[0].mesh, model.meshes[0].0);
        assert!(model.warnings.is_empty());
    }
}

#[test]
fn what_cannot_be_drawn_is_left_out_with_a_warning() {
    let model = import_json(&file(1, &[0, 1])).unwrap();
    assert!(model.meshes.is_empty());
    assert!(model.warnings[0].contains("lines"), "{:?}", model.warnings);
}

#[test]
fn materials_keep_their_values_and_images() {
    let mut file = file(4, &[0, 1, 2]);
    file["extensionsUsed"] = json!(["KHR_materials_emissive_strength"]);
    file["images"] = json!([{ "uri": "red%20paint.png" }, { "uri": "missing.png" }]);
    file["samplers"] = json!([{ "wrapS": 33071 }]);
    file["textures"] = json!([{ "source": 0, "sampler": 0 }, { "source": 1 }]);
    file["materials"] = json!([{
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.5, 0.25, 1, 0.75],
            "metallicFactor": 0.0,
            "baseColorTexture": { "index": 0 }
        },
        "normalTexture": { "index": 1, "scale": 2 },
        "emissiveFactor": [1, 0.5, 0],
        "extensions": { "KHR_materials_emissive_strength": { "emissiveStrength": 4 } },
        "alphaMode": "MASK",
        "doubleSided": true
    }]);
    file["meshes"][0]["primitives"][0]["material"] = json!(0);
    let model = import_json(&file).unwrap();
    let (name, material) = &model.materials[0];
    assert_eq!(model.nodes[0].meshes[0].material, *name);
    let expected = Material {
        color: Vec3::new(0.5, 0.25, 1.0),
        roughness: 1.0,
        metallic: 0.0,
        emission: Vec3::new(4.0, 2.0, 0.0),
        opacity: 0.75,
        relief: 2.0,
        cutoff: Some(0.5),
        double_sided: true,
        images: scene_types::MaterialImages {
            color: Some(model.name("image/0")),
            normal: Some(model.name("image/1")),
            ..Default::default()
        },
    };
    assert_eq!(*material, expected);
    let [(name, image)] = &model.images[..] else {
        panic!("only one image exists");
    };
    assert_eq!(*name, model.name("image/0"));
    assert_eq!(image.pixels(), [255, 0, 0, 255]);
    assert_eq!(image.wrap, [Wrap::Clamp, Wrap::Repeat]);
    assert!(model.warnings[0].contains("missing.png"));
}

#[test]
fn nodes_keep_their_tree_their_cameras_and_their_lights() {
    let content = json!({
        "asset": { "version": "2.0" },
        "extensionsUsed": ["KHR_lights_punctual", "OTHER_extension"],
        "extensions": { "KHR_lights_punctual": { "lights": [
            { "type": "point", "intensity": 4, "color": [1, 0, 0] },
            { "type": "directional" },
            { "type": "spot", "spot": {} }
        ] } },
        "cameras": [{ "type": "perspective", "perspective": { "yfov": 1.0, "znear": 0.5 } }],
        "nodes": [
            { "name": "Child", "translation": [1, 2, 3], "camera": 0 },
            { "name": "Parent", "scale": [2, 2, 2], "children": [0, 2, 3, 4] },
            { "extensions": { "KHR_lights_punctual": { "light": 0 } } },
            { "extensions": { "KHR_lights_punctual": { "light": 1 } } },
            { "extensions": { "KHR_lights_punctual": { "light": 2 } } }
        ],
        "scenes": [{ "nodes": [1] }]
    });
    let model = import_json(&content).unwrap();
    assert_eq!(model.nodes.len(), 5);
    let parent = &model.nodes[0];
    assert_eq!((parent.name.as_str(), parent.parent), ("Parent", None));
    assert_eq!(parent.transform.scale, Vec3::splat(2.0));
    assert!(model.nodes[1..].iter().all(|node| node.parent == Some(0)));
    let find = |name: &str| model.nodes.iter().find(|node| node.name == name).unwrap();
    let child = find("Child");
    assert_eq!(child.transform.translation, Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(child.camera.unwrap().near, 0.5);
    let Some(ImportedLight::Point(light)) = find("Node 2").light else {
        panic!("it is a point light");
    };
    assert_eq!(
        (light.color, light.intensity, light.range),
        (Vec3::X, 4.0, 20.0)
    );
    let sun = find("Node 3").light;
    assert!(matches!(sun, Some(ImportedLight::Directional(_))));
    assert_eq!(find("Node 4").light, None);
    assert_eq!(model.warnings.len(), 2, "{:?}", model.warnings);
}

#[test]
fn a_binary_file_works_too() {
    let mut content = file(4, &[0, 1, 2, 0, 2, 3]);
    content["buffers"][0].as_object_mut().unwrap().remove("uri");
    let mut json = content.to_string().into_bytes();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut binary = square();
    binary.extend([0, 1, 2, 0, 2, 3, 0, 0]);
    let length = (12 + 8 + json.len() + 8 + binary.len()) as u32;
    let mut file = b"glTF".to_vec();
    file.extend(
        [2, length, json.len() as u32]
            .map(u32::to_le_bytes)
            .concat(),
    );
    file.extend(b"JSON");
    file.extend(json);
    file.extend((binary.len() as u32).to_le_bytes());
    file.extend(b"BIN\0");
    file.extend(binary);
    let model = import(&file, "test.glb").unwrap();
    assert_square(&model.meshes[0].1);
}

#[test]
fn a_file_that_cannot_work_is_refused() {
    assert!(import(b"not a model", "test.gltf").is_err());
    let mut content = file(4, &[0, 1, 2]);
    content["buffers"][0]["byteLength"] = json!(1000);
    let error = import_json(&content).unwrap_err().to_string();
    assert!(error.contains("cut short"), "{error}");
    let mut content = file(4, &[0, 1, 2]);
    content["extensionsUsed"] = json!(["OTHER_extension"]);
    content["extensionsRequired"] = json!(["OTHER_extension"]);
    assert!(import_json(&content).is_err());
}
