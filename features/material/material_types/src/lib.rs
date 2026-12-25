//! Materials and images that are files of the project, so that the user can change them.
//!
//! The name of such an asset is the path of its file, from the folder of the assets. What
//! the user changes is in memory until the scene is saved, see [`MaterialFiles`].

mod commands;
mod editable;
mod files;
mod format;

pub use commands::{Patch, PutImage, PutMaterial, ReplacePixels, swap_pixels};
pub use editable::{NewMaterial, free_path, is_editable, make_editable, new_material};
pub use files::{FileState, MaterialFiles, digest, fingerprint};
pub use format::{ImageUse, MaterialFile, encode_image, image_paths};

/// Files of materials end with it.
pub const EXTENSION: &str = "material";
/// Where the files that the editor creates go, from the folder of the assets.
pub const MATERIAL_FOLDER: &str = "materials";
pub const IMAGE_FOLDER: &str = "textures";

/// Whether this name of a material is the path of a file, rather than a part of a model.
///
/// # Arguments
///
/// * `name` - The name of the material.
pub fn is_material_file(name: &str) -> bool {
    has_extension(name, &[EXTENSION])
}

/// The same for the image of a material.
///
/// # Arguments
///
/// * `name` - The name of the image.
pub fn is_image_file(name: &str) -> bool {
    has_extension(name, &IMAGE_EXTENSIONS)
}

/// Those that can be read and written, in lower case.
pub const IMAGE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// Whether a name ends with one of these extensions, in capitals or not.
///
/// # Arguments
///
/// * `name` - Any name.
/// * `known` - The extensions, without the dot.
fn has_extension(name: &str, known: &[&str]) -> bool {
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    end.is_some_and(|end| known.contains(&end.as_str()))
}
