use engine_api::{Assets, Batch, Command, Extensions};
use material_types::{IMAGE_FOLDER, PutImage, PutMaterial, free_path};
use scene_types::{Image, Material, MaterialImages};

engine_api::extension_point! {
    /// The images that a material can have.
    pub MaterialSlots("material.slots"): MaterialSlot
}

/// A place for an image in a material.
#[derive(Clone, Copy, Debug)]
pub struct MaterialSlot {
    /// A stable name, prefixed by the plugin.
    pub id: &'static str,
    pub label: &'static str,
    /// The one with the smallest number comes first.
    pub order: i32,
    /// What its channels are for.
    pub parts: &'static [SlotPart],
    /// Added to the name of the material to name a new image, such as "color".
    pub suffix: &'static str,
    /// Where the name of the image is.
    pub image: fn(&mut MaterialImages) -> &mut Option<String>,
    /// A pixel of a new image, for the material to look the same with it.
    pub blank: fn(&Material) -> [u8; 4],
    /// Changes the material when it gets a new image, since they are multiplied.
    pub prepare: fn(&mut Material),
}

/// Something that the user can paint alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotPart {
    pub label: &'static str,
    /// Red, green, blue and alpha.
    pub channels: [bool; 4],
    /// Painted with colors, rather than with levels of gray.
    pub is_color: bool,
}

impl MaterialSlot {
    /// Name of the image that a material has there.
    ///
    /// # Arguments
    ///
    /// * `material` - The material.
    pub fn image_of(&self, material: &Material) -> Option<String> {
        let mut images = material.images.clone();
        (self.image)(&mut images).take()
    }
}

/// Every slot, in order.
///
/// # Arguments
///
/// * `extensions` - What the plugins bring to the editor.
pub fn slots(extensions: &Extensions) -> Vec<MaterialSlot> {
    let slots = extensions.get::<MaterialSlots>();
    let mut slots: Vec<_> = slots.filter_map(|slot| slot.call(|it| *it)).collect();
    slots.sort_by_key(|slot| (slot.order, slot.id));
    slots
}

/// Gives a new image to a material that is a file. Returns the name of the image. `None` if
/// images cannot have this size.
///
/// # Arguments
///
/// * `assets` - The files of the project that are loaded.
/// * `path` - The file, from the folder of the project.
/// * `material` - The material.
/// * `slot` - Which image of the material it is.
/// * `size` - In pixels.
pub fn add_image(
    assets: &Assets,
    path: &str,
    material: &Material,
    slot: &MaterialSlot,
    size: [u32; 2],
) -> Option<(String, Batch)> {
    let mut material = material.clone();
    let image = Image::filled(size, (slot.blank)(&material)).ok()?;
    let name = path.rsplit('/').next().unwrap_or(path);
    let name = name.rsplit_once('.').map_or(name, |(start, _)| start);
    let name = format!("{name} {}", slot.suffix);
    let image_path = free_path(assets, IMAGE_FOLDER, &name, "png");
    (slot.prepare)(&mut material);
    *(slot.image)(&mut material.images) = Some(image_path.clone());
    let changes: Vec<Box<dyn Command>> = vec![
        Box::new(PutImage {
            path: image_path.clone(),
            image: Some(image),
        }),
        Box::new(PutMaterial {
            path: path.to_owned(),
            material: Some(material),
        }),
    ];
    Some((image_path, Batch(changes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::ecs::World;
    use glam::Vec3;
    use material_types::MaterialFiles;

    const SLOT: MaterialSlot = MaterialSlot {
        id: "test.color",
        label: "Color",
        order: 0,
        parts: &[],
        suffix: "color",
        image: |images| &mut images.color,
        blank: |_| [9, 8, 7, 255],
        prepare: |material| material.color = Vec3::ONE,
    };

    #[test]
    fn a_new_image_takes_the_place_of_the_value() {
        let mut assets = Assets::default();
        let red = Material {
            color: Vec3::X,
            ..Material::default()
        };
        assets.insert("materials/Red.material", red.clone());
        let (name, change) =
            add_image(&assets, "materials/Red.material", &red, &SLOT, [2, 2]).unwrap();
        assert_eq!(name, "textures/Red color.png");
        let mut world = World::new();
        world.insert_resource(assets);
        world.insert_resource(MaterialFiles::default());
        let undo = Box::new(change).apply(&mut world).unwrap();
        let material = |world: &World| {
            let assets = world.resource::<Assets>().unwrap();
            let material = assets.get::<Material>("materials/Red.material");
            material.unwrap().clone()
        };
        assert_eq!(SLOT.image_of(&material(&world)), Some(name.clone()));
        assert_eq!(material(&world).color, Vec3::ONE);
        undo.apply(&mut world).unwrap();
        assert_eq!(material(&world), red);
        let assets = world.resource::<Assets>().unwrap();
        assert!(assets.get::<Image>(&name).is_none());
    }
}
