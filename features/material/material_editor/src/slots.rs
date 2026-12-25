//! The images of a material.

use crate::surface::to_screen;
use glam::Vec3;
use material_editor_types::{MaterialSlot, SlotPart};

pub const COLOR: &str = "material.color";
pub const ROUGHNESS_METALLIC: &str = "material.roughness_metallic";
pub const RELIEF: &str = "material.normal";
pub const OCCLUSION: &str = "material.occlusion";
pub const EMISSION: &str = "material.emission";

/// The color of a relief that does not go out of the surface.
const FLAT_RELIEF: [u8; 4] = [128, 128, 255, 255];

pub const ALL: [MaterialSlot; 5] = [
    MaterialSlot {
        id: COLOR,
        label: "Color",
        order: 0,
        parts: &[SlotPart {
            label: "Color",
            channels: [true; 4],
            is_color: true,
        }],
        suffix: "color",
        image: |images| &mut images.color,
        blank: |material| {
            let [red, green, blue] = to_screen(material.color);
            [red, green, blue, 255]
        },
        prepare: |material| material.color = Vec3::ONE,
    },
    MaterialSlot {
        id: ROUGHNESS_METALLIC,
        label: "Roughness and metallic",
        order: 10,
        parts: &[
            SlotPart {
                label: "Roughness",
                channels: [false, true, false, false],
                is_color: false,
            },
            SlotPart {
                label: "Metallic",
                channels: [false, false, true, false],
                is_color: false,
            },
        ],
        suffix: "surface",
        image: |images| &mut images.roughness_metallic,
        blank: |material| {
            let [roughness, metallic] = [material.roughness, material.metallic].map(level);
            [255, roughness, metallic, 255]
        },
        prepare: |material| (material.roughness, material.metallic) = (1.0, 1.0),
    },
    MaterialSlot {
        id: RELIEF,
        label: "Relief",
        order: 20,
        parts: &[SlotPart {
            label: "Relief",
            channels: [true, true, true, false],
            is_color: true,
        }],
        suffix: "relief",
        image: |images| &mut images.normal,
        blank: |_| FLAT_RELIEF,
        prepare: |_| {},
    },
    MaterialSlot {
        id: OCCLUSION,
        label: "Occlusion",
        order: 30,
        parts: &[SlotPart {
            label: "Occlusion",
            channels: [true, true, true, false],
            is_color: false,
        }],
        suffix: "occlusion",
        image: |images| &mut images.occlusion,
        blank: |_| [255; 4],
        prepare: |_| {},
    },
    MaterialSlot {
        id: EMISSION,
        label: "Emission",
        order: 40,
        parts: &[SlotPart {
            label: "Emission",
            channels: [true, true, true, false],
            is_color: true,
        }],
        suffix: "emission",
        image: |images| &mut images.emission,
        blank: |material| {
            let strength = material.emission.max_element();
            let color = material.emission / strength.max(f32::MIN_POSITIVE);
            let [red, green, blue] = to_screen(color);
            [red, green, blue, 255]
        },
        prepare: |material| {
            let strength = material.emission.max_element();
            material.emission = Vec3::splat(if strength > 0.0 { strength } else { 1.0 });
        },
    },
];

/// The byte of a level.
///
/// # Arguments
///
/// * `value` - From 0 to 1.
fn level(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use scene_types::Material;

    /// What the shader makes of the image and of the material together.
    #[test]
    fn a_new_image_does_not_change_how_the_material_looks() {
        let mut material = Material {
            color: Vec3::new(0.5, 0.0, 1.0),
            roughness: 0.25,
            metallic: 0.75,
            emission: Vec3::new(0.0, 4.0, 2.0),
            ..Material::default()
        };
        let [color, surface, _, _, emission] = ALL.map(|slot| (slot.blank)(&material));
        ALL.iter().for_each(|slot| (slot.prepare)(&mut material));
        assert_eq!(color, [188, 0, 255, 255]);
        assert_eq!(material.color, Vec3::ONE);
        assert_eq!(surface, [255, 64, 191, 255]);
        assert_eq!([material.roughness, material.metallic], [1.0; 2]);
        assert_eq!(emission, [0, 255, 188, 255]);
        assert_eq!(material.emission, Vec3::splat(4.0));
    }

    #[test]
    fn a_material_that_does_not_glow_can_be_painted_to() {
        let mut material = Material::default();
        let slot = &ALL[4];
        assert_eq!((slot.blank)(&material), [0, 0, 0, 255]);
        (slot.prepare)(&mut material);
        assert_eq!(material.emission, Vec3::ONE);
    }
}
