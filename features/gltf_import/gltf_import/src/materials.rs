use crate::FileContent;
use glam::Vec3;
use gltf::material::AlphaMode;
use import_types::ImportedModel;
use scene_types::{Material, MaterialImages, Transparency};

/// Adds the materials of the file, and the one of the format if a mesh has none.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `content` - The file.
pub fn import(model: &mut ImportedModel, content: &FileContent) {
    for material in content.document.materials() {
        let converted = convert(model, content, &material);
        let name = name(content, &material).to_owned();
        model.materials.push((name, converted));
    }
    let mut primitives = content.document.meshes().flat_map(|mesh| mesh.primitives());
    let missing = primitives.find(|primitive| primitive.material().index().is_none());
    if let Some(primitive) = missing {
        let converted = convert(model, content, &primitive.material());
        let name = content.names.default_material.clone();
        model.materials.push((name, converted));
    }
}

/// Name of the asset of a material.
///
/// # Arguments
///
/// * `content` - The file.
/// * `material` - The material.
pub fn name<'a>(content: &'a FileContent, material: &gltf::Material) -> &'a str {
    let names = &content.names;
    let index = material.index();
    index.map_or(&names.default_material, |index| &names.materials[index])
}

/// Reads a material. What the engine does not know is a warning.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `content` - The file.
/// * `material` - The material.
fn convert(
    model: &mut ImportedModel,
    content: &FileContent,
    material: &gltf::Material,
) -> Material {
    let shine = material.pbr_metallic_roughness();
    let [r, g, b, opacity] = shine.base_color_factor();
    let strength = material.emissive_strength().unwrap_or(1.0);
    if material.alpha_mode() == AlphaMode::Blend {
        model.warn("transparent materials are drawn as opaque");
    }
    Material {
        color: Vec3::new(r, g, b),
        roughness: shine.roughness_factor(),
        metallic: shine.metallic_factor(),
        emission: Vec3::from(material.emissive_factor()) * strength,
        opacity,
        relief: material
            .normal_texture()
            .map_or(1.0, |normal| normal.scale()),
        occlusion: material.occlusion_texture().map_or(1.0, |it| it.strength()),
        transparency: match material.alpha_mode() {
            AlphaMode::Opaque => Transparency::None,
            AlphaMode::Mask => Transparency::Holes(material.alpha_cutoff().unwrap_or(0.5)),
            AlphaMode::Blend => Transparency::Blended,
        },
        double_sided: material.double_sided(),
        images: find_images(model, content, material),
    }
}

/// Names of the images of a material.
///
/// # Arguments
///
/// * `model` - The model that is read.
/// * `content` - The file.
/// * `material` - The material.
fn find_images(
    model: &mut ImportedModel,
    content: &FileContent,
    material: &gltf::Material,
) -> MaterialImages {
    let shine = material.pbr_metallic_roughness();
    let mut name = |texture: gltf::Texture, coordinates: u32| {
        if coordinates > 0 {
            model.warn("images only follow the first texture coordinates");
        }
        content.names.images[texture.index()].clone()
    };
    let color = shine.base_color_texture();
    let roughness_metallic = shine.metallic_roughness_texture();
    let normal = material.normal_texture();
    let occlusion = material.occlusion_texture();
    let emission = material.emissive_texture();
    MaterialImages {
        color: color.map(|it| name(it.texture(), it.tex_coord())),
        roughness_metallic: roughness_metallic.map(|it| name(it.texture(), it.tex_coord())),
        normal: normal.map(|it| name(it.texture(), it.tex_coord())),
        occlusion: occlusion.map(|it| name(it.texture(), it.tex_coord())),
        emission: emission.map(|it| name(it.texture(), it.tex_coord())),
    }
}
