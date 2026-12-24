use crate::resources::read_uri;
use gltf::image::Source;
use gltf::texture::{MagFilter, WrappingMode};
use gltf::{Document, Texture};
use import_types::{ImportError, ImportedModel, SourceFile};
use scene_types::{Filter, Image, Wrap};

/// Each texture becomes an image, because it decides how its image is repeated.
pub fn import(
    model: &mut ImportedModel,
    file: &SourceFile,
    document: &Document,
    buffers: &[Vec<u8>],
) -> Result<(), ImportError> {
    for texture in document.textures() {
        match read_image(&texture, file, buffers) {
            Ok(image) => model.images.push((name(model, &texture), image)),
            Err(error) => model.warn(format!("image {}: {error}", texture.source().index())),
        }
    }
    Ok(())
}

pub fn name(model: &ImportedModel, texture: &Texture) -> String {
    model.name(&format!("image/{}", texture.index()))
}

fn read_image(
    texture: &Texture,
    file: &SourceFile,
    buffers: &[Vec<u8>],
) -> Result<Image, ImportError> {
    let read;
    let encoded = match texture.source().source() {
        Source::Uri { uri, .. } => {
            read = read_uri(file, uri)?;
            &read[..]
        }
        Source::View { view, .. } => {
            let buffer = &buffers[view.buffer().index()];
            let content = buffer.get(view.offset()..view.offset() + view.length());
            content.ok_or_else(|| ImportError::new("its data is out of the buffer"))?
        }
    };
    let failed = |error: &dyn std::fmt::Display| ImportError::new(error.to_string());
    let decoded = image::load_from_memory(encoded).map_err(|error| failed(&error))?;
    let pixels = decoded.into_rgba8();
    let size = pixels.dimensions().into();
    let mut image = Image::new(size, pixels.into_raw()).map_err(|error| failed(&error))?;
    let sampler = texture.sampler();
    image.wrap = [sampler.wrap_s(), sampler.wrap_t()].map(wrap);
    if sampler.mag_filter() == Some(MagFilter::Nearest) {
        image.filter = Filter::Pixelated;
    }
    Ok(image)
}

fn wrap(mode: WrappingMode) -> Wrap {
    match mode {
        WrappingMode::Repeat => Wrap::Repeat,
        WrappingMode::MirroredRepeat => Wrap::Mirror,
        WrappingMode::ClampToEdge => Wrap::Clamp,
    }
}
