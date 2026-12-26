use engine_api::ecs::Resource;

/// Whether to compress the images of the materials, which then take less room on the card. It changes them a little. It is
/// in the settings of the view. The images that are already compressed stay so.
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
