use egui::{EventFilter, Id, Rect, Response, TextureId};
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
    player: Option<PlayerView>,
}

/// Where the player looks at the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerView {
    /// What has the focus of egui while the game gets the keyboard and the mouse.
    pub focus: Id,
    pub area: Rect,
    /// Which one of the [`Party`](crate::Party). `None` for the game of the scene.
    pub game: Option<usize>,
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
    /// Which one of the [`Party`](crate::Party) to draw. `None` for the scene.
    pub game: Option<usize>,
}

impl ViewRequest {
    /// A view of the scene. For one of a game of the [`Party`](crate::Party), set `game`
    /// after.
    ///
    /// # Arguments
    ///
    /// * `size` - The size, in pixels of the screen and not in points of egui.
    /// * `viewpoint` - Where to look from. `None` for the camera of the scene.
    pub fn new(size: [u32; 2], viewpoint: Option<Viewpoint>) -> Self {
        Self {
            size,
            viewpoint,
            pipeline: None,
            overlays: Vec::new(),
            settings: ResourceMap::default(),
            game: None,
        }
    }
}

impl View {
    /// Asks for an image, to call at each frame. The texture gets its content after the
    /// panel is drawn and before the window shows it, so there is no delay. `None` until
    /// there is a first image.
    ///
    /// # Arguments
    ///
    /// * `request` - What to draw.
    pub fn draw(&mut self, request: ViewRequest) -> Option<TextureId> {
        self.request = Some(request);
        self.texture
    }

    /// Starts again from nothing, when the errors may be gone.
    pub fn restart(&mut self) {
        self.is_restarted = true;
    }

    /// Lets the user play over the image, to call at each frame while the game runs. The
    /// keyboard and the mouse are for the game from the first call until the user clicks
    /// somewhere else, and again after a click there.
    ///
    /// # Arguments
    ///
    /// * `response` - What the user does with the image.
    pub fn play(&mut self, response: &Response) {
        self.play_in(response, None, self.player.is_none());
    }

    /// Same as [`play`](Self::play), for a game of the [`Party`](crate::Party). Of the views
    /// that show one, the first gets the keyboard when it starts.
    ///
    /// # Arguments
    ///
    /// * `response` - What the user does with the image.
    /// * `game` - The position of the game.
    pub fn play_party(&mut self, response: &Response, game: usize) {
        let is_first = response.ctx.memory(|memory| memory.focused().is_none());
        let is_new = self.player.is_none();
        self.play_in(response, Some(game), is_new && is_first);
    }

    /// Gives the keyboard and the mouse to a game while the image has the focus. The
    /// game also gets the keys that usually move the focus.
    ///
    /// # Arguments
    ///
    /// * `response` - What the user does with the image.
    /// * `game` - The position of the game in the party. `None` for the one of the editor.
    /// * `starts` - Whether to take the focus without a click.
    fn play_in(&mut self, response: &Response, game: Option<usize>, starts: bool) {
        if starts || response.clicked() {
            response.request_focus();
        }
        self.player = Some(PlayerView {
            focus: response.id,
            area: response.rect,
            game,
        });
        let filter = EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        };
        let memory = |memory: &mut egui::Memory| memory.set_focus_lock_filter(response.id, filter);
        response.ctx.memory_mut(memory);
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

    /// `None` if the panel never called [`View::play`] or [`View::play_party`] for the games
    /// that run.
    pub fn player(&self) -> Option<PlayerView> {
        self.player
    }

    /// Forgets the game that is over.
    pub fn stop_playing(&mut self) {
        self.player = None;
    }

    /// Gives the image that was asked for. For the editor.
    ///
    /// # Arguments
    ///
    /// * `texture` - The image, if there is one.
    /// * `errors` - What went wrong.
    pub fn finish(&mut self, texture: Option<TextureId>, errors: Vec<String>) {
        self.texture = texture;
        self.errors = errors;
    }
}
