//! What plugins of the editor share about the files of the project.

mod actions;
mod file_field;
mod files;
mod kind;

pub use actions::{AddAsset, OpenAsset};
pub use file_field::{FileChoices, file_field};
pub use files::{AssetFiles, Listing, name_of, parent_of};
pub use kind::{
    AssetKind, AssetKinds, KindInfo, can_open, kind_of, kinds, open, picture, related, spawn,
};
