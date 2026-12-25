//! Reads the images that lights go through.

use engine_api::ecs::{Access, FnSystem, Resource, SystemConfig, SystemContext};
use engine_api::{Assets, Task, Tasks};
use image::imageops::{FilterType, resize};
use image::{ImageBuffer, Rgba};
use import_types::{ImportError, ImportReport, ImportReports, SourceFile, decode_image};
use light_types::{LightMask, PointLight};
use scene_types::Image;
use std::collections::BTreeMap;

/// The files that are being read.
#[derive(Resource, Default)]
#[resource(id = "import.masks")]
pub struct ReadingMasks(BTreeMap<String, Task<Content>>);

/// Linear values, with enough of them for what is dark.
type LightImage = ImageBuffer<Rgba<u16>, Vec<u16>>;
type Content = Result<LightMask, ImportError>;

/// When all the light goes through.
const MOST: f32 = u16::MAX as f32;

pub fn system() -> SystemConfig {
    let access = Access::new()
        .query::<&PointLight>()
        .read_resource::<Tasks>()
        .write_resource::<Assets>()
        .write_resource::<ImportReports>()
        .write_resource::<ReadingMasks>();
    let system = FnSystem::new("import.masks", access, import_masks);
    // It forgets the reports of the files that changed.
    SystemConfig::new(system).after("import.models")
}

fn import_masks(ctx: &mut SystemContext<'_>) {
    let resources = (
        ctx.resource::<Tasks>(),
        ctx.resource_mut::<Assets>(),
        ctx.resource_mut::<ImportReports>(),
        ctx.resource_mut::<ReadingMasks>(),
    );
    let (Some(tasks), Some(mut assets), Some(mut reports), Some(mut reading)) = resources else {
        return;
    };
    for light in ctx.query::<&PointLight>().iter() {
        let path = &light.mask;
        if path.is_empty() || reports.0.contains_key(path) {
            continue;
        }
        let file = SourceFile::new(assets.folder.clone(), path);
        reading
            .0
            .insert(path.clone(), tasks.start(move || read(&file)));
        reports.0.insert(path.clone(), ImportReport::Reading);
    }
    reading.0.retain(|path, task| {
        // Files changed since.
        if reports.0.get(path) != Some(&ImportReport::Reading) {
            return false;
        }
        let Some(content) = task.take() else {
            return true;
        };
        let content = content.unwrap_or_else(|panic| Err(ImportError::new(panic)));
        let report = match content {
            Ok(mask) => {
                assets.insert(path, mask);
                ImportReport::Imported(Vec::new())
            }
            Err(error) => {
                assets.remove::<LightMask>(path);
                ImportReport::Failed(error)
            }
        };
        reports.0.insert(path.clone(), report);
        false
    });
}

fn read(file: &SourceFile) -> Content {
    let image = decode_image(&file.read()?)?;
    mask(&image).ok_or_else(|| ImportError::new("the image cannot be made into a mask"))
}

/// Averages are made with the light that goes through, not with the values of a screen.
fn mask(image: &Image) -> Option<LightMask> {
    let [width, height] = image.size();
    let image = ImageBuffer::from_raw(width, height, image.pixels())?;
    let mut level = to_light(&image);
    let levels = (0..LightMask::LEVELS).map(|index| {
        let [width, height] = LightMask::level_size(index);
        level = resize(&level, width, height, FilterType::Triangle);
        to_screen(&level)
    });
    LightMask::new(levels.collect())
}

/// Nothing stops the light where the image is transparent.
fn to_light(image: &ImageBuffer<Rgba<u8>, &[u8]>) -> LightImage {
    let values: [f32; 256] = std::array::from_fn(|value| linear(value as f32 / 255.0));
    ImageBuffer::from_fn(image.width(), image.height(), |x, y| {
        let [colors @ .., alpha] = image.get_pixel(x, y).0;
        let alpha = f32::from(alpha) / 255.0;
        let through = |color: u8| 1.0 + (values[usize::from(color)] - 1.0) * alpha;
        let [r, g, b] = colors.map(|color| (through(color) * MOST).round() as u16);
        Rgba([r, g, b, u16::MAX])
    })
}

fn to_screen(image: &LightImage) -> Vec<u8> {
    let pixels = image.pixels().flat_map(|pixel| {
        let shown = |value: u16| encoded(f32::from(value) / MOST) * 255.0;
        pixel.0.map(|value| shown(value).round() as u8)
    });
    pixels.collect()
}

fn linear(value: f32) -> f32 {
    match value <= 0.040_45 {
        true => value / 12.92,
        false => ((value + 0.055) / 1.055).powf(2.4),
    }
}

fn encoded(value: f32) -> f32 {
    match value <= 0.003_130_8 {
        true => value * 12.92,
        false => 1.055 * value.powf(1.0 / 2.4) - 0.055,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(pixels: [[u8; 4]; 4]) -> Image {
        Image::new([2, 2], pixels.concat()).unwrap()
    }

    #[test]
    fn a_mask_seen_from_far_away_lets_the_same_light_through() {
        let [black, white] = [[0, 0, 0, 255], [255; 4]];
        let mask = mask(&image([black, white, white, black])).unwrap();
        let last = mask.levels().last().unwrap();
        // Half of the light, as a screen shows it.
        assert!(last.chunks(4).all(|it| it[0].abs_diff(188) < 6), "{last:?}");
    }

    #[test]
    fn a_transparent_image_stops_nothing() {
        let mask = mask(&image([[0; 4]; 4])).unwrap();
        assert!(mask.levels().all(|level| level.iter().all(|it| *it == 255)));
    }
}
