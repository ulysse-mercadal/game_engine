use egui::TextureId;
use engine_api::ResourceMap;
use render_api::{Pipeline, Viewpoint};
use std::sync::Arc;

/// Image of the scene, drawn for a panel. Each panel has its own.
#[derive(Default)]
pub struct View {
    request: Option<ViewRequest>,
    texture: Option<TextureId>,
    errors: Vec<String>,
    is_restarted: bool,
}

#[non_exhaustive]
pub struct ViewRequest {
    pub size: [u32; 2],
    /// `None` for the camera of the scene.
    pub viewpoint: Option<Viewpoint>,
    /// `None` for the one of the project.
    pub pipeline: Option<Arc<Pipeline>>,
    /// Drawn over the image, in this order. See [`Pipeline::add_overlay`].
    pub overlays: Vec<Arc<Pipeline>>,
    /// What the passes need to know about this view, for extractors.
    pub settings: ResourceMap,
}

impl ViewRequest {
    /// The size is in pixels of the screen, not in points of egui.
    pub fn new(size: [u32; 2], viewpoint: Option<Viewpoint>) -> Self {
        Self {
            size,
            viewpoint,
            pipeline: None,
            overlays: Vec::new(),
            settings: ResourceMap::default(),
        }
    }
}

impl View {
    /// Asks for an image, to call at each frame. The texture gets its content after the
    /// panel is drawn and before the window shows it, so there is no delay. `None` until
    /// there is a first image.
    pub fn draw(&mut self, request: ViewRequest) -> Option<TextureId> {
        self.request = Some(request);
        self.texture
    }

    /// Starts again from nothing, when the errors may be gone.
    pub fn restart(&mut self) {
        self.is_restarted = true;
    }

    /// Why the last image could not be drawn. The one before stays in the texture.
    pub fn errors(&self) -> &[String] {
        &self.errors
    }
}

/// For the editor.
impl View {
    /// `None` if the panel did not draw the scene since the last call.
    pub fn take_request(&mut self) -> Option<ViewRequest> {
        self.request.take()
    }

    /// Whether a panel asked to restart since the last call.
    pub fn take_restart(&mut self) -> bool {
        std::mem::take(&mut self.is_restarted)
    }

    pub fn finish(&mut self, texture: Option<TextureId>, errors: Vec<String>) {
        self.texture = texture;
        self.errors = errors;
    }
}
