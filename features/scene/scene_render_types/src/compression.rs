use engine_api::ecs::Resource;

/// Whether to compress the images of the materials, which then take less room on the card. It changes them a little. It is
/// in the settings of the view, and only counts for the images that are not on the card yet.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
#[resource(id = "scene.compression")]
pub struct Compression {
    pub is_on: bool,
}

impl Default for Compression {
    fn default() -> Self {
        Self { is_on: true }
    }
}
