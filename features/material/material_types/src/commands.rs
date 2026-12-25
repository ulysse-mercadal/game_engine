use crate::MaterialFiles;
use engine_api::ecs::{Resource, World};
use engine_api::{Asset, Assets, Command, CommandError};
use scene_types::{Area, Image, Material};

/// Adds a material that is a file of the project, replaces it, or removes it from the
/// memory. The file is only written with the scene.
pub struct PutMaterial {
    pub path: String,
    pub material: Option<Material>,
}

/// The same for an image.
pub struct PutImage {
    pub path: String,
    pub image: Option<Image>,
}

impl Command for PutMaterial {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let material = put(world, &self.path, self.material)?;
        Ok(Box::new(Self {
            path: self.path,
            material,
        }))
    }
}

impl Command for PutImage {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let image = put(world, &self.path, self.image)?;
        Ok(Box::new(Self {
            path: self.path,
            image,
        }))
    }

    fn bytes(&self) -> usize {
        self.image.as_ref().map_or(0, |image| image.pixels().len())
    }
}

/// Puts an asset in the place of another one, and returns what was there.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `path` - The file, from the folder of the project.
/// * `asset` - What to put. `None` takes away what is there.
fn put<A: Asset + Clone>(
    world: &mut World,
    path: &str,
    asset: Option<A>,
) -> Result<Option<A>, CommandError> {
    let mut assets = resource::<Assets>(world)?;
    let mut files = resource::<MaterialFiles>(world)?;
    let old = assets.get::<A>(path).cloned();
    match asset {
        Some(asset) => {
            assets.insert(path, asset);
            files.add(path);
        }
        None => {
            assets.remove::<A>(path);
            files.forget(path);
        }
    }
    Ok(old)
}

/// A resource that the command needs.
///
/// # Arguments
///
/// * `world` - The scene.
fn resource<R: Resource>(
    world: &World,
) -> Result<impl std::ops::DerefMut<Target = R> + '_, CommandError> {
    let missing = || CommandError::new(format!("the resource `{}` is missing", R::ID));
    world.resource_mut::<R>().ok_or_else(missing)
}

/// New pixels for a part of an image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub area: Area,
    /// Row by row.
    pub pixels: Vec<u8>,
}

/// Changes parts of an image. They must not overlap.
pub struct ReplacePixels {
    /// Name of the image.
    pub image: String,
    pub patches: Vec<Patch>,
}

impl Command for ReplacePixels {
    fn apply(mut self: Box<Self>, world: &mut World) -> Result<Box<dyn Command>, CommandError> {
        let mut assets = resource::<Assets>(world)?;
        let name = &self.image;
        let changed = assets.edit(name, |image: &mut Image| {
            swap_pixels(image, &mut self.patches)
        });
        let missing = || CommandError::new(format!("the image `{name}` is not there anymore"));
        changed.ok_or_else(missing)??;
        drop(assets);
        Ok(self)
    }

    fn bytes(&self) -> usize {
        self.patches.iter().map(|patch| patch.pixels.len()).sum()
    }
}

/// Puts the patches in the image, and what was there in the patches. Nothing changes on
/// error.
///
/// # Arguments
///
/// * `image` - The image.
/// * `patches` - The squares to change.
///
/// # Errors
///
/// Fails if a patch does not fit in the image.
pub fn swap_pixels(image: &mut Image, patches: &mut [Patch]) -> Result<(), CommandError> {
    let [width, height] = image.size();
    let fits = |patch: &Patch| {
        let ends = [0, 1].map(|axis| patch.area.min[axis].checked_add(patch.area.size[axis]));
        let is_inside =
            ends[0].is_some_and(|it| it <= width) && ends[1].is_some_and(|it| it <= height);
        is_inside && patch.pixels.len() == patch.area.pixel_count() * 4
    };
    if !patches.iter().all(fits) {
        return Err(CommandError::new("the image has another size now"));
    }
    for patch in patches {
        let old = image.replace(patch.area, &patch.pixels);
        patch.pixels = old.map_err(|error| CommandError::new(error.to_string()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut world = World::new();
        world.insert_resource(Assets::default());
        world.insert_resource(MaterialFiles::default());
        world
    }

    /// The pixels of the image. `None` if it is not there.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    fn pixels(world: &World) -> Option<Vec<u8>> {
        let assets = world.resource::<Assets>().unwrap();
        Some(assets.get::<Image>("a.png")?.pixels().to_vec())
    }

    /// A square of a single level.
    ///
    /// # Arguments
    ///
    /// * `min` - Its top left corner, in pixels.
    /// * `value` - The level of each channel.
    fn patch(min: [u32; 2], value: u8) -> Patch {
        Patch {
            area: Area { min, size: [1, 1] },
            pixels: vec![value; 4],
        }
    }

    #[test]
    fn an_image_can_be_added_changed_and_all_undone() {
        let mut world = world();
        let add = Box::new(PutImage {
            path: "a.png".to_owned(),
            image: Some(Image::filled([2, 1], [0; 4]).unwrap()),
        });
        let remove = add.apply(&mut world).unwrap();
        let paint = Box::new(ReplacePixels {
            image: "a.png".to_owned(),
            patches: vec![patch([1, 0], 5)],
        });
        let clean = paint.apply(&mut world).unwrap();
        assert_eq!(pixels(&world).unwrap(), [0, 0, 0, 0, 5, 5, 5, 5]);
        let paint = clean.apply(&mut world).unwrap();
        assert_eq!(pixels(&world).unwrap(), [0; 8]);
        remove.apply(&mut world).unwrap();
        assert_eq!(pixels(&world), None);
        assert!(paint.apply(&mut world).is_err());
    }

    #[test]
    fn a_patch_out_of_the_image_changes_nothing() {
        let mut image = Image::filled([2, 1], [0; 4]).unwrap();
        let mut patches = [patch([0, 0], 5), patch([2, 0], 5)];
        assert!(swap_pixels(&mut image, &mut patches).is_err());
        assert_eq!(image.pixels(), [0; 8]);
    }
}
