use import_types::{SourceFile, decode_image};
use material_types::{ImageUse, MaterialFile, digest, fingerprint, is_material_file};
use scene_types::Image;
use std::path::PathBuf;

pub enum Content {
    /// With the digest of the file.
    Material(u64, Box<MaterialFile>),
    /// With the digest of the file, and the fingerprint of the image.
    Image(u64, u64, Image),
}

pub fn read(folder: PathBuf, path: &str, usage: ImageUse) -> Result<Content, String> {
    let content = SourceFile::new(folder, path).read();
    let content = content.map_err(|error| error.to_string())?;
    let digest = digest(&content);
    if is_material_file(path) {
        let file = MaterialFile::parse(&content)?;
        return Ok(Content::Material(digest, Box::new(file)));
    }
    let mut image = decode_image(&content).map_err(|error| error.to_string())?;
    let ImageUse { wrap, filter } = usage;
    (image.wrap, image.filter) = (wrap, filter);
    Ok(Content::Image(digest, fingerprint(&image), image))
}
