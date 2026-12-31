//! Reads files made by hand, small enough to know what they must give.

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use engine::Engine;
use engine_api::Assets;
use engine_api::Extensions;
use glam::{Quat, Vec3};
use import_types::{
    ImportError, ImportedComponent, ImportedLight, ImportedModel, Importer, Importers, SourceFile,
};
use scene_types::{Material, Mesh, Transparency, Wrap};
use serde_json::{Value, json};
use skeleton_types::{Bone, Clip, Influences, Skeleton, Skin};

/// Imports a file written in a folder that also has the image `red paint.png`.
///
/// # Arguments
///
/// * `content` - The file.
/// * `name` - Name of the file.
fn import(content: &[u8], name: &str) -> Result<ImportedModel, ImportError> {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join(name), content).unwrap();
    std::fs::write(folder.path().join("red paint.png"), red_pixel()).unwrap();
    let file = SourceFile::new(folder.path(), name);
    with_importer(|importer| importer.import(&file))
}

/// Uses the plugin as the one that imports models does.
///
/// # Arguments
///
/// * `run` - What to do with it.
fn with_importer<R>(run: impl FnOnce(&dyn Importer) -> R) -> R {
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
    importer.call(run).expect("the plugin does not panic")
}

/// Imports a file made of text.
///
/// # Arguments
///
/// * `content` - The file.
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
///
/// # Arguments
///
/// * `mode` - How the corners are linked, as a number of the format.
/// * `corners` - Places of the corners in the square.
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
///
/// # Arguments
///
/// * `mesh` - The mesh.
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
    file["images"] = json!([{ "uri": "red%20paint.png", "name": "Red" }, { "uri": "missing.png" }]);
    file["samplers"] = json!([{ "wrapS": 33071 }]);
    file["textures"] = json!([{ "source": 0, "sampler": 0 }, { "source": 1 }]);
    file["materials"] = json!([{
        "pbrMetallicRoughness": {
            "baseColorFactor": [0.5, 0.25, 1, 0.75],
            "metallicFactor": 0.0,
            "baseColorTexture": { "index": 0 }
        },
        "normalTexture": { "index": 1, "scale": 2 },
        "occlusionTexture": { "index": 0, "strength": 0.25 },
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
        occlusion: 0.25,
        transparency: Transparency::Holes(0.5),
        double_sided: true,
        images: scene_types::MaterialImages {
            color: Some(model.name("image/Red")),
            occlusion: Some(model.name("image/Red")),
            normal: Some(model.name("image#1")),
            ..Default::default()
        },
    };
    assert_eq!(*material, expected);
    let [(name, image)] = &model.images[..] else {
        panic!("only one image exists");
    };
    assert_eq!(*name, model.name("image/Red"));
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
    assert_eq!(child.camera.as_ref().unwrap().near, 0.5);
    let Some(ImportedLight::Point(light)) = &find("Node 2").light else {
        panic!("it is a point light");
    };
    assert_eq!(
        (light.color, light.candela(), light.range),
        (Vec3::X, 4.0, 20.0)
    );
    let sun = &find("Node 3").light;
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
    let error = import_json(&content).unwrap_err().to_string();
    assert!(error.contains("`OTHER_extension`"), "{error}");
}

/// Changes one value of a file, or adds it.
///
/// # Arguments
///
/// * `content` - The file.
/// * `pointer` - Where it is, such as `/nodes/0`.
/// * `value` - The new value.
fn change(content: &mut Value, pointer: &str, value: Value) {
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    match content.pointer_mut(parent).unwrap() {
        Value::Array(items) => items[key.parse::<usize>().unwrap()] = value,
        parent => parent[key] = value,
    }
}

#[test]
fn a_malformed_mesh_is_left_out() {
    let sparse = json!({
        "count": 1,
        "indices": { "bufferView": 1, "componentType": 5121 },
        "values": { "bufferView": 0 }
    });
    let huge_sparse = json!({
        "count": 100_000_000_000_u64, "componentType": 5126, "type": "VEC3",
        "min": [0, 0, 0], "max": [1, 1, 0], "sparse": sparse
    });
    for (pointer, value) in [
        ("/accessors/0/count", json!(0)),
        ("/accessors/0/count", json!(5)),
        ("/accessors/0", huge_sparse),
        ("/accessors/1/componentType", json!(5126)),
        ("/accessors/1/byteOffset", json!(u64::MAX)),
        ("/bufferViews/0/byteOffset", json!(u64::MAX)),
        ("/bufferViews/0/byteLength", json!(1000)),
    ] {
        let mut content = file(4, &[0, 1, 2]);
        change(&mut content, pointer, value.clone());
        let model = import_json(&content).unwrap();
        assert!(model.meshes.is_empty(), "{pointer} = {value}");
        assert_eq!(model.warnings.len(), 1, "{pointer} = {value}");
    }
    for name in ["NORMAL", "TEXCOORD_0"] {
        let mut content = file(4, &[0, 1, 2]);
        let attributes = "/meshes/0/primitives/0/attributes";
        change(&mut content, &format!("{attributes}/{name}"), json!(1));
        assert!(import_json(&content).unwrap().meshes.is_empty(), "{name}");
    }
}

/// The numbers of a file are light, and those of a mesh are for a screen.
#[test]
fn a_mesh_has_the_colors_of_its_file() {
    let mut content = file(4, &[0, 1, 2]);
    let colors = [[1.0, 0.0, 0.0], [0.5, 0.5, 0.5], [0.0, 1.0, 2.0], [0.0; 3]];
    let colors = colors.iter().flatten().copied().flat_map(f32::to_le_bytes);
    let colors: Vec<_> = colors.collect();
    let uri = BASE64_STANDARD.encode(&colors);
    let uri = format!("data:application/octet-stream;base64,{uri}");
    let buffers = content["buffers"].as_array_mut().unwrap();
    buffers.push(json!({ "uri": uri, "byteLength": 48 }));
    let views = content["bufferViews"].as_array_mut().unwrap();
    views.push(json!({ "buffer": 1, "byteLength": 48 }));
    let accessors = content["accessors"].as_array_mut().unwrap();
    accessors.push(json!({ "bufferView": 2, "componentType": 5126, "count": 4, "type": "VEC3" }));
    let attributes = "/meshes/0/primitives/0/attributes";
    change(&mut content, &format!("{attributes}/COLOR_0"), json!(2));
    let model = import_json(&content).unwrap();
    assert!(model.warnings.is_empty());
    let colors = model.meshes[0].1.vertices().iter().map(|it| it.color);
    let expected = [[255, 0, 0, 255], [188, 188, 188, 255], [0, 255, 255, 255]];
    assert!(colors.eq(expected));
}

#[test]
fn a_malformed_image_is_left_out() {
    for image in [
        json!({}),
        json!({ "bufferView": 0 }),
        json!({ "bufferView": 0, "uri": "red.png" }),
        json!({ "bufferView": 0, "mimeType": "image/png" }),
    ] {
        let mut content = file(4, &[0, 1, 2]);
        content["images"] = json!([image]);
        content["textures"] = json!([{ "source": 0 }]);
        let model = import_json(&content).unwrap();
        assert!(model.images.is_empty());
        assert_eq!(model.warnings.len(), 1);
    }
}

#[test]
fn nodes_that_are_not_a_tree_are_refused() {
    for nodes in [
        json!([{ "children": [0] }]),
        json!([{ "children": [1, 2] }, { "children": [3] }, { "children": [3] }, {}]),
    ] {
        let mut content = file(4, &[0, 1, 2]);
        content["nodes"] = nodes;
        let error = import_json(&content).unwrap_err().to_string();
        assert!(error.contains("several parents"), "{error}");
    }
}

#[test]
fn a_flattened_node_keeps_a_valid_place() {
    let flat = json!([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1]);
    for node in [
        json!({ "matrix": flat }),
        json!({ "rotation": [0, 0, 0, 0] }),
    ] {
        let mut content = file(4, &[0, 1, 2]);
        content["nodes"] = json!([node]);
        let model = import_json(&content).unwrap();
        assert!(model.nodes[0].transform.affine().is_finite());
        assert_eq!(model.warnings.len(), 1);
    }
}

/// The default material of the format is a rough metal.
#[test]
fn names_come_from_the_file_unless_they_are_shared() {
    let mut content = file(4, &[0, 1, 2]);
    content["materials"] = json!([{ "name": "Wood" }, { "name": "Paint" }, { "name": "Paint" }]);
    let model = import_json(&content).unwrap();
    let names = model.materials.iter().map(|(name, _)| name.as_str());
    let expected = [
        "test.gltf#material/Wood",
        "test.gltf#material#1",
        "test.gltf#material#2",
        "test.gltf#default material",
    ];
    assert!(names.eq(expected));
    let (name, material) = &model.materials[3];
    assert_eq!((material.roughness, material.metallic), (1.0, 1.0));
    assert_eq!(model.nodes[0].meshes[0].material, *name);
}

#[test]
fn the_files_that_another_needs_are_listed() {
    let content = json!({
        "asset": { "version": "2.0" },
        "buffers": [
            { "byteLength": 3, "uri": "data:application/octet-stream;base64,AAAA" },
            { "byteLength": 3, "uri": "parts/tree.bin" },
            { "byteLength": 3 },
        ],
        "images": [{ "uri": "red%20paint.png" }, { "bufferView": 0, "mimeType": "image/png" }],
    });
    let json = content.to_string().into_bytes();
    let mut binary = b"glTF".to_vec();
    binary.extend([2, 0, 0, 0, 0, 0, 0, 0]);
    binary.extend((json.len() as u32).to_le_bytes());
    binary.extend(b"JSON");
    binary.extend(&json);
    binary.extend(b"what comes after is not read");
    let folder = tempfile::tempdir().unwrap();
    for (name, content) in [("a.gltf", json), ("a.glb", binary)] {
        let file = folder.path().join(name);
        std::fs::write(&file, content).unwrap();
        let related = with_importer(|importer| importer.related(&file));
        assert_eq!(
            related,
            Ok(vec!["parts/tree.bin".into(), "red paint.png".into()])
        );
    }
}

/// The square, pulled by the node `Arm`, which turns a quarter around Z in two seconds.
///
/// Its two matrices go one step back along X.
fn bent_file() -> Value {
    let mut file = file(4, &[0, 1, 2, 0, 2, 3]);
    let mut data: Vec<u8> = [0_u8, 1, 0, 0].repeat(4);
    let numbers =
        |numbers: &[f32]| -> Vec<u8> { numbers.iter().flat_map(|it| it.to_le_bytes()).collect() };
    data.extend(numbers(&[0.25, 0.75, 0.0, 0.0].repeat(4)));
    let mut matrix = [0.0; 16];
    (0..4).for_each(|i| matrix[i * 5] = 1.0);
    matrix[12] = -1.0;
    data.extend(numbers(&matrix.repeat(2)));
    data.extend(numbers(&[0.0, 2.0]));
    let half = std::f32::consts::FRAC_1_SQRT_2;
    data.extend(numbers(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, half, half]));
    let uri = format!(
        "data:application/octet-stream;base64,{}",
        BASE64_STANDARD.encode(&data)
    );
    let mut push = |list: &str, value: Value| file[list].as_array_mut().unwrap().push(value);
    push("buffers", json!({ "uri": uri, "byteLength": data.len() }));
    let sizes = [16, 64, 128, 8, 32];
    let mut offset = 0;
    for size in sizes {
        push(
            "bufferViews",
            json!({ "buffer": 1, "byteOffset": offset, "byteLength": size }),
        );
        offset += size;
    }
    push(
        "accessors",
        json!({ "bufferView": 2, "componentType": 5121, "count": 4, "type": "VEC4" }),
    );
    push(
        "accessors",
        json!({ "bufferView": 3, "componentType": 5126, "count": 4, "type": "VEC4" }),
    );
    push(
        "accessors",
        json!({ "bufferView": 4, "componentType": 5126, "count": 2, "type": "MAT4" }),
    );
    let times = json!({
        "bufferView": 5, "componentType": 5126, "count": 2, "type": "SCALAR",
        "min": [0], "max": [2]
    });
    push("accessors", times);
    push(
        "accessors",
        json!({ "bufferView": 6, "componentType": 5126, "count": 2, "type": "VEC4" }),
    );
    file["meshes"][0]["primitives"][0]["attributes"] =
        json!({ "POSITION": 0, "JOINTS_0": 2, "WEIGHTS_0": 3 });
    file["nodes"] = json!([
        { "mesh": 0, "skin": 0 },
        { "name": "Shoulder", "children": [2] },
        { "name": "Arm" }
    ]);
    file["skins"] = json!([{ "name": "Body", "joints": [1, 2], "inverseBindMatrices": 4 }]);
    file["animations"] = json!([{
        "name": "Wave",
        "channels": [{ "sampler": 0, "target": { "node": 2, "path": "rotation" } }],
        "samplers": [{ "input": 5, "output": 6 }]
    }]);
    file["scenes"][0]["nodes"] = json!([0, 1]);
    file
}

/// The square has no normal, so each triangle gets its own vertices.
#[test]
fn bones_and_animations_are_read() {
    let model = import_json(&bent_file()).unwrap();
    assert!(model.warnings.is_empty(), "{:?}", model.warnings);
    let mut assets = Assets::default();
    for asset in model.assets {
        asset.insert(&mut assets);
    }
    let skeleton = assets.get::<Skeleton>("test.gltf#skin/Body").unwrap();
    let names: Vec<_> = skeleton.bones.iter().map(|bone| &bone.name).collect();
    assert_eq!(names, ["Shoulder", "Arm"]);
    let first = skeleton.bones[0].from_mesh.translation;
    assert_eq!(Vec3::from(first), Vec3::NEG_X);

    let influences = assets.get::<Influences>(&model.meshes[0].0).unwrap();
    assert_eq!(influences.all().len(), 6);
    assert_eq!(influences.all()[5].bones[..2], [1, 0]);
    assert_eq!(influences.all()[5].weights[..2], [0.75, 0.25]);

    let clip = assets.get::<Clip>("test.gltf#animation/Wave").unwrap();
    assert_eq!((clip.seconds, clip.tracks.len()), (2.0, 1));
    assert_eq!(clip.tracks[0].bone, "Arm");
    let turned = clip.tracks[0].rotation.as_ref().unwrap().at(1.0);
    let expected = Quat::from_rotation_z(std::f32::consts::FRAC_PI_4);
    assert!(turned.abs_diff_eq(expected, 1e-5), "{turned}");

    let node = |name: &str| model.nodes.iter().find(|node| node.name == name).unwrap();
    let bone = ImportedComponent::new(Bone {
        name: "Arm".to_owned(),
    });
    assert_eq!(node("Arm").components, [bone]);
    let skeleton = "test.gltf#skin/Body".to_owned();
    let skin = ImportedComponent::new(Skin { skeleton });
    assert_eq!(node("Node 0").mesh_components, [skin]);
}

/// At the end, one of the lists goes out of the file.
#[test]
fn broken_bones_and_animations_are_left_out_with_a_warning() {
    let mut file = bent_file();
    file["accessors"][2]["componentType"] = json!(5126);
    file["accessors"][4]["count"] = json!(1);
    file["accessors"][6]["count"] = json!(1);
    let model = import_json(&file).unwrap();
    assert_eq!(model.warnings.len(), 3, "{:?}", model.warnings);
    assert_eq!(model.meshes.len(), 1);
    file["accessors"][5]["count"] = json!(1000);
    assert!(import_json(&file).is_ok());
}

#[test]
fn a_file_cut_before_its_length_is_refused() {
    for length in [0_u32, 11] {
        let mut file = b"glTF".to_vec();
        file.extend([2, length].map(u32::to_le_bytes).concat());
        assert!(import(&file, "test.glb").is_err(), "{length}");
    }
    assert!(import(b"glTF", "test.glb").is_err());
}

/// The same data counts as many times as it is used, since each mesh has its own copy.
#[test]
fn a_tiny_file_cannot_ask_for_all_the_memory() {
    let mut content = file(4, &[0, 1, 2]);
    let sparse = json!({
        "count": 1,
        "indices": { "bufferView": 1, "componentType": 5121 },
        "values": { "bufferView": 0 }
    });
    let accessor = json!({
        "count": (1 << 22) - 1, "componentType": 5126, "type": "VEC3",
        "min": [0, 0, 0], "max": [1, 1, 0], "sparse": sparse
    });
    change(&mut content, "/accessors/0", accessor);
    let primitive = json!({ "attributes": { "POSITION": 0 } });
    change(
        &mut content,
        "/meshes/0/primitives",
        json!(vec![primitive; 40]),
    );
    let model = import_json(&content).unwrap();
    let count = model.meshes.iter().map(|(_, mesh)| mesh.vertices().len());
    assert!(count.sum::<usize>() < 1 << 26);
    assert_eq!(model.warnings.len(), 1, "{:?}", model.warnings);
}

#[test]
fn an_image_that_is_listed_twice_is_read_once() {
    let mut content = file(4, &[0, 1, 2]);
    let image = json!({ "uri": "red%20paint.png" });
    content["images"] = json!([image, image]);
    content["textures"] = json!([{ "source": 0 }, { "source": 1 }]);
    let model = import_json(&content).unwrap();
    let [first, second] = &model.images[..] else {
        panic!("there are {} images", model.images.len());
    };
    assert!(std::ptr::eq(first.1.pixels(), second.1.pixels()));
}

/// The name of each object has those of all its parents.
#[test]
fn a_tree_that_is_too_deep_is_refused() {
    let chain = |length: usize| {
        let mut content = file(4, &[0, 1, 2]);
        let nodes = (1..length).map(|child| json!({ "children": [child] }));
        content["nodes"] = nodes.chain([json!({ "mesh": 0 })]).collect();
        import_json(&content)
    };
    assert_eq!(chain(200).unwrap().nodes.len(), 200);
    let error = chain(20_000).unwrap_err().to_string();
    assert!(error.contains("too deep"), "{error}");
}

#[test]
fn an_animation_that_moves_nothing_known_is_refused() {
    for target in [
        json!({ "node": 99, "path": "rotation" }),
        json!({ "node": 2, "path": "pointer" }),
    ] {
        let mut content = bent_file();
        change(&mut content, "/animations/0/channels/0/target", target);
        let error = import_json(&content).unwrap_err().to_string();
        assert!(error.contains("animation 0"), "{error}");
    }
}

#[test]
fn a_mesh_without_its_positions_is_refused() {
    let mut content = file(4, &[0, 1, 2]);
    let position = "/meshes/0/primitives/0/attributes/POSITION";
    change(&mut content, position, json!(99));
    let error = import_json(&content).unwrap_err().to_string();
    assert!(error.contains("mesh 0"), "{error}");
}

/// The names of the objects are numbered in this order, so what is added at the end of a file
/// must come last.
#[test]
fn nodes_are_in_the_order_of_the_file() {
    let content = json!({
        "asset": { "version": "2.0" },
        "nodes": [
            { "name": "A", "children": [2, 3] },
            { "name": "B" },
            { "name": "C" },
            { "name": "D" }
        ],
        "scenes": [{ "nodes": [0, 1] }]
    });
    let model = import_json(&content).unwrap();
    let nodes = model.nodes.iter().map(|it| (it.name.as_str(), it.parent));
    let nodes: Vec<_> = nodes.collect();
    let expected = [("A", None), ("C", Some(0)), ("D", Some(0)), ("B", None)];
    assert_eq!(nodes, expected);
}

#[test]
fn a_camera_without_its_lens_is_left_out() {
    let flat = json!({ "xmag": 1, "ymag": 1, "zfar": 10, "znear": 0.1 });
    let deep = json!({ "yfov": 1, "znear": 0.1 });
    for camera in [
        json!({ "type": "perspective", "orthographic": flat }),
        json!({ "type": "orthographic", "perspective": deep }),
    ] {
        let content = json!({
            "asset": { "version": "2.0" },
            "cameras": [camera],
            "nodes": [{ "camera": 0 }],
            "scenes": [{ "nodes": [0] }]
        });
        let model = import_json(&content).unwrap();
        assert!(model.nodes[0].camera.is_none());
        assert_eq!(model.warnings.len(), 1, "{:?}", model.warnings);
    }
}

#[test]
fn colors_of_an_unknown_type_are_refused() {
    for (kind, number) in [("SCALAR", 5126), ("VEC2", 5126), ("VEC3", 5125)] {
        let mut content = file(4, &[0, 1, 2]);
        let accessors = content["accessors"].as_array_mut().unwrap();
        accessors.push(json!({
            "bufferView": 0, "componentType": number, "count": 4, "type": kind
        }));
        let color = "/meshes/0/primitives/0/attributes/COLOR_0";
        change(&mut content, color, json!(2));
        let model = import_json(&content).unwrap();
        assert!(model.meshes.is_empty(), "{kind}");
        assert!(model.warnings[0].contains("wrong type"), "{kind}");
    }
}

/// A neighbor folder often has the images. Nothing else is taken from there.
#[test]
fn only_the_data_of_a_model_is_needed_from_other_folders() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("test.gltf");
    let related = |uri: &str| {
        let content = json!({ "images": [{ "uri": uri }] });
        std::fs::write(&path, content.to_string()).unwrap();
        with_importer(|importer| importer.related(&path))
    };
    for uri in ["../textures/red.PNG", "../a.bin", "data/a.raw"] {
        assert_eq!(related(uri), Ok(vec![uri.to_owned()]));
    }
    for uri in ["../secret", "../letters/bank.pdf", "a/%2E%2E/../b.txt"] {
        assert!(related(uri).is_err(), "{uri}");
    }
}
