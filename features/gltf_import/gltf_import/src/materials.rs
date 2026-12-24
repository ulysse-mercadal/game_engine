use crate::images;
use glam::Vec3;
use gltf::Document;
use gltf::material::AlphaMode;
use import_types::ImportedModel;
use scene_types::{Material, MaterialImages};

pub fn import(model: &mut ImportedModel, document: &Document) {
    for material in document.materials() {
        let name = name(model, &material);
        let material = convert(model, &material);
        model.materials.push((name, material));
    }
}

pub fn name(model: &ImportedModel, material: &gltf::Material) -> String {
    match material.index() {
        Some(index) => model.name(&format!("material/{index}")),
        None => String::new(),
    }
}

fn convert(model: &mut ImportedModel, material: &gltf::Material) -> Material {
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
        cutoff: match material.alpha_mode() {
            AlphaMode::Mask => Some(material.alpha_cutoff().unwrap_or(0.5)),
            AlphaMode::Opaque | AlphaMode::Blend => None,
        },
        double_sided: material.double_sided(),
        images: find_images(model, material),
    }
}

fn find_images(model: &mut ImportedModel, material: &gltf::Material) -> MaterialImages {
    let shine = material.pbr_metallic_roughness();
    let mut name = |texture: gltf::Texture, coordinates: u32| {
        if coordinates > 0 {
            model.warn("images only follow the first texture coordinates");
        }
        images::name(model, &texture)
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
