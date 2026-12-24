use crate::FileContent;
use crate::resources::read_uri;
use crate::validate::{check_image, view_range};
use gltf::Texture;
use gltf::image::Source;
use gltf::texture::{MagFilter, WrappingMode};
use image::{ImageReader, Limits};
use import_types::{ImportError, ImportedModel, SourceFile};
use scene_types::{Filter, Image, Wrap};
use std::collections::HashMap;
use std::io::Cursor;

/// The largest side that most graphics cards accept.
const MAX_SIDE: u32 = 16384;

/// Each texture becomes an image, because it decides how its image is repeated. Those
/// that use the same image share its pixels.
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
    let failed = |error: &dyn std::fmt::Display| ImportError::new(error.to_string());
    let reader = ImageReader::new(Cursor::new(encoded)).with_guessed_format();
    let mut reader = reader.map_err(|error| failed(&error))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|error| failed(&error))?;
    let pixels = decoded.into_rgba8();
    Image::new(pixels.dimensions().into(), pixels.into_raw()).map_err(|error| failed(&error))
}

/// Far away images are always smoothed, whatever the file asks for.
fn sampled(mut image: Image, texture: &Texture) -> Image {
    let sampler = texture.sampler();
    image.wrap = [sampler.wrap_s(), sampler.wrap_t()].map(wrap);
    if sampler.mag_filter() == Some(MagFilter::Nearest) {
        image.filter = Filter::Pixelated;
    }
    image
}

fn wrap(mode: WrappingMode) -> Wrap {
    match mode {
        WrappingMode::Repeat => Wrap::Repeat,
        WrappingMode::MirroredRepeat => Wrap::Mirror,
        WrappingMode::ClampToEdge => Wrap::Clamp,
    }
}
