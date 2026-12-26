use asset_editor_types::AssetKind;
use editor_api::WorldView;
use editor_api::ui_kit::Icon;

/// Files with the places of the vertices of a mesh, image by image.
pub struct CacheFiles;

impl CacheFiles {
    pub const ID: &str = "mesh_cache.file";
}

impl AssetKind for CacheFiles {
    fn id(&self) -> &'static str {
        Self::ID
    }

    fn label(&self) -> &'static str {
        "Mesh caches"
    }

    fn icon(&self) -> Icon {
        Icon::Animation
    }

    fn extensions(&self, _: WorldView) -> Vec<String> {
        ["mdd", "pc2"].map(str::to_owned).to_vec()
    }
}
