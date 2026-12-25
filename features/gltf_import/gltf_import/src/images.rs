use crate::FileContent;
use crate::resources::read_uri;
use crate::validate::{check_image, view_range};
use gltf::Texture;
use gltf::image::Source;
use gltf::texture::{MagFilter, WrappingMode};
use import_types::{ImportError, ImportedModel, SourceFile, decode_image};
use scene_types::{Filter, Image, Wrap};
use std::collections::HashMap;

/// Each texture becomes an image, because it decides how its image is repeated. Those
/// that use the same image share its pixels.
///
/// # Arguments
///
/// * `model` - Where to add the images.
/// * `file` - The file.
/// * `content` - What is in the file.
pub fn import(model: &mut ImportedModel, file: &SourceFile, content: &FileContent) {
    let mut decoded = HashMap::new();
    for texture in content.document.textures() {
        let index = texture.source().index();
        let image = decoded.entry(index).or_insert_with(|| {
            let image = decode(&texture.source(), file, content);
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

/// Reads an image, which can be in the file or next to it.
///
/// # Arguments
///
/// * `image` - The image.
/// * `file` - The file.
/// * `content` - What is in the file.
fn decode(
    image: &gltf::Image,
    file: &SourceFile,
    content: &FileContent,
) -> Result<Image, ImportError> {
    check_image(&content.document.as_json().images[image.index()])?;
    let read;
    let encoded = match image.source() {
        Source::Uri { uri, .. } => {
            read = read_uri(file, uri)?;
            &read[..]
        }
        Source::View { view, .. } => &content.buffers[view.buffer().index()][view_range(&view)?],
    };
    decode_image(encoded)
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
