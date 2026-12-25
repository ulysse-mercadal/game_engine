use crate::FileContent;
use crate::resources::read_uri;
use crate::validate::{check_image, view_range};
use gltf::Texture;
use gltf::image::Source;
use gltf::texture::{MagFilter, WrappingMode};
use import_types::{ImportError, ImportedModel, SourceFile, decode_image, image_size};
use scene_types::{Filter, Image, Wrap};
use std::collections::HashMap;

/// How many pixels a whole file can have, 64 images of 4096 by 4096. An image that is all of
/// one color is tiny on the disk, so a small file could ask for all the memory.
const MAX_PIXELS: usize = 1 << 30;

/// Where the data of an image is, since several images of a file can have the same.
#[derive(PartialEq, Eq, Hash)]
enum Data<'a> {
    Uri(&'a str),
    View(usize),
}

/// Each texture becomes an image, because it decides how its image is repeated. Those
/// that use the same image share its pixels.
///
/// # Arguments
///
/// * `model` - Gets the images, and a warning for each one that cannot be read.
/// * `file` - Gives the files next to it.
/// * `content` - What the file has.
pub fn import(model: &mut ImportedModel, file: &SourceFile, content: &FileContent) {
    let mut decoded = HashMap::new();
    let mut left = MAX_PIXELS;
    for texture in content.document.textures() {
        let source = texture.source();
        let index = source.index();
        if let Err(error) = check_image(&content.document.as_json().images[index]) {
            model.warn(format!("image {index}: {error}"));
            continue;
        }
        let data = match source.source() {
            Source::Uri { uri, .. } => Data::Uri(uri),
            Source::View { view, .. } => Data::View(view.index()),
        };
        let image = decoded.entry(data).or_insert_with(|| {
            let image = decode(&source, file, content, &mut left);
            image
                .map_err(|error| model.warn(format!("image {index}: {error}")))
                .ok()
        });
        if let Some(image) = image {
            let name = content.names.images[texture.index()].clone();
            model.images.push((name, sampled(image.clone(), &texture)));
        }
    }
}

/// Reads the pixels of an image.
///
/// # Arguments
///
/// * `image` - Its data has a place, which was checked.
/// * `file` - Gives the files next to it.
/// * `content` - What the file has.
/// * `left` - How many pixels the file can still have. Those of this image are taken out.
///
/// # Errors
///
/// Fails if the data is missing or damaged, or if it has more pixels than `left`.
fn decode(
    image: &gltf::Image,
    file: &SourceFile,
    content: &FileContent,
    left: &mut usize,
) -> Result<Image, ImportError> {
    let read;
    let encoded = match image.source() {
        Source::Uri { uri, .. } => {
            read = read_uri(file, uri)?;
            &read[..]
        }
        Source::View { view, .. } => &content.buffers[view.buffer().index()][view_range(&view)?],
    };
    take_pixels(image_size(encoded)?, left)?;
    decode_image(encoded)
}

/// Counts the pixels of one more image.
///
/// # Arguments
///
/// * `size` - Width and height of the image.
/// * `left` - How many pixels there can still be.
///
/// # Errors
///
/// Fails if there would be too many. Nothing is counted then.
fn take_pixels(size: [u32; 2], left: &mut usize) -> Result<(), ImportError> {
    let count = (size[0] as usize).saturating_mul(size[1] as usize);
    let rest = left.checked_sub(count);
    *left = rest.ok_or_else(|| ImportError::new("the images of the file are too large"))?;
    Ok(())
}

/// The image, repeated and smoothed as the texture asks. Far away images are always
/// smoothed, whatever the file asks for.
///
/// # Arguments
///
/// * `image` - The image.
/// * `texture` - The texture that shows it.
fn sampled(mut image: Image, texture: &Texture) -> Image {
    let sampler = texture.sampler();
    image.wrap = [sampler.wrap_s(), sampler.wrap_t()].map(wrap);
    if sampler.mag_filter() == Some(MagFilter::Nearest) {
        image.filter = Filter::Pixelated;
    }
    image
}

/// What is beyond a side of an image.
///
/// # Arguments
///
/// * `mode` - What the file asks for.
fn wrap(mode: WrappingMode) -> Wrap {
    match mode {
        WrappingMode::Repeat => Wrap::Repeat,
        WrappingMode::MirroredRepeat => Wrap::Mirror,
        WrappingMode::ClampToEdge => Wrap::Clamp,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_images_of_a_file_have_a_limit_together() {
        let mut left = MAX_PIXELS;
        for _ in 0..4 {
            assert!(take_pixels([16384; 2], &mut left).is_ok());
        }
        assert!(take_pixels([1, 1], &mut left).is_err());
        assert!(take_pixels([u32::MAX; 2], &mut left).is_err());
    }
}
