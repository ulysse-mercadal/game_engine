use import_types::{SourceFile, decode_image};
use material_types::{MaterialFile, digest, is_material_file};
use scene_types::{Filter, Image, Wrap};
use std::path::PathBuf;

/// With the digest of the file.
pub enum Content {
    Material(u64, Box<MaterialFile>),
    Image(u64, Image),
}

/// What a material says about an image that it uses.
#[derive(Clone, Copy, Debug, Default)]
pub struct ImageUse {
    pub wrap: [Wrap; 2],
    pub filter: Filter,
}

pub fn read(folder: PathBuf, path: &str, usage: Option<ImageUse>) -> Result<Content, String> {
    let content = SourceFile::new(folder, path).read();
    let content = content.map_err(|error| error.to_string())?;
    let digest = digest(&content);
    if is_material_file(path) {
        let file = MaterialFile::parse(&content)?;
        return Ok(Content::Material(digest, Box::new(file)));
    }
    let mut image = decode_image(&content).map_err(|error| error.to_string())?;
    let ImageUse { wrap, filter } = usage.unwrap_or_default();
    (image.wrap, image.filter) = (wrap, filter);
    Ok(Content::Image(digest, image))
}
