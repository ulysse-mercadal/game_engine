//! One of the games that run, to play in it.

use editor_api::egui::{Align2, Image, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{
    Icon, Theme, empty_state, error_details, line_text, size, small_choice, text_width, tr,
};
use editor_api::{GameState, Panel, PanelContext, ViewRequest, egui};
use scene_render_types::camera_viewpoint;

pub struct GameView {
    title: &'static str,
    /// Position of the game in the party.
    game: usize,
}

impl GameView {
    /// The first player. The server comes before.
    pub fn first() -> Self {
        Self {
            title: "First game",
            game: 1,
        }
    }

    /// A panel that shows the second game, next to the first one.
    pub fn second() -> Self {
        Self {
            title: "Second game",
            game: 2,
        }
    }
}

impl Panel for GameView {
    fn title(&self) -> &str {
        self.title
    }

    fn icon(&self) -> Icon {
        Icon::Play
    }

    fn is_full(&self) -> bool {
        true
    }

    /// There may be fewer games than the last time, since the user can ask for fewer
    /// players: the last one is then shown.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let count = ctx.party.games().len();
        let shown = (count > 0).then(|| self.game.min(count - 1));
        let world = shown.map_or(ctx.world, |game| ctx.party.games()[game].world);
        if camera_viewpoint(&world.query()).is_none() {
            let help = tr("Add a camera to the scene to see the game.");
            return empty_state(ui, Icon::Camera, tr("No camera"), help);
        }
        let area = ui.available_rect_before_wrap();
        let pixels = area.size() * ui.ctx().pixels_per_point();
        let mut request = ViewRequest::new([pixels.x as u32, pixels.y as u32], None);
        request.game = shown;
        if let Some(texture) = ctx.view.draw(request) {
            Image::new((texture, area.size()))
                .corner_radius(size::PANEL_RADIUS)
                .paint_at(ui, area);
        }
        match shown {
            Some(game) => self.play(ui, area, game, ctx),
            None => show_stopped(ui, area),
        }
        if !ctx.view.errors().is_empty() {
            let place = area.shrink(12.0).with_min_y(area.center().y);
            let mut inside = ui.new_child(UiBuilder::new().max_rect(place));
            error_details(&mut inside, &ctx.view.errors().join("\n"), place.height());
        }
    }
}

impl GameView {
    /// Gives the mouse and the keys to a game while its image has the focus, and lets
    /// the user choose which game to show.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw it.
    /// * `area` - Where its image is.
    /// * `game` - Its position among the games.
    /// * `ctx` - What the panel can read and change.
    fn play(&mut self, ui: &mut Ui, area: Rect, game: usize, ctx: &mut PanelContext) {
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        if ctx.party.state() == GameState::Running {
            ctx.view.play_party(&response, game);
        }
        if response.has_focus() {
            let line = Stroke::new(2.0, Theme::of(ui).green_text);
            let painter = ui.painter();
            painter.rect_stroke(area, size::PANEL_RADIUS, line, StrokeKind::Inside);
        }
        let place = Rect::from_min_size(area.min + vec2(10.0, 10.0), vec2(200.0, size::ROW));
        let mut inside = ui.new_child(UiBuilder::new().max_rect(place));
        let games = ctx.party.games();
        let names: Vec<_> = games.iter().map(|game| game.name).collect();
        let chosen = small_choice(&mut inside, tr("Game to show"), names[game], &names);
        if let Some(chosen) = chosen {
            self.game = chosen;
        }
    }
}

/// Tells how to start the games, over the scene, as long as there is none.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `area` - Where the image of the scene is.
fn show_stopped(ui: &Ui, area: Rect) {
    let theme = Theme::of(ui);
    let text = tr("Start the games in the panel “Connection”");
    let font = egui::FontId::proportional(12.0);
    let width = text_width(ui, text, font.clone()) + 28.0;
    let place = area.center_bottom() - vec2(0.0, 24.0);
    let place = Rect::from_center_size(place, vec2(width.min(area.width()), size::FIELD));
    let radius = place.height() / 2.0;
    ui.painter().rect_filled(place, radius, theme.menu);
    let inside = place.shrink2(vec2(14.0, 0.0));
    line_text(ui, inside, text, font, theme.text, Align2::LEFT_CENTER);
}
