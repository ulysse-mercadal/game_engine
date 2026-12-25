use crate::hand::{Hand, Painting, Place, Shown};
use crate::settings::{PaintSettings, Source};
use crate::surface::Surfaces;
use crate::target::Target;
use crate::uv_lines::UvLines;
use editor_api::egui::{Align, Color32, Layout, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Icon, empty_state, tool_button, tool_toggle, tr};
use editor_api::{GameState, Panel, PanelContext};
use engine_api::Assets;
use glam::{UVec2, Vec2};
use material_editor_types::{ImagePlace, ImageView, can_show};
use paint_types::{Canvas, FlatCanvas};
use scene_types::{Image, Mesh};

/// The texture that is painted, flat.
#[derive(Default)]
pub struct ImagePanel {
    view: ImageView,
    hides_uvs: bool,
    uvs: UvLines,
}

impl Panel for ImagePanel {
    fn title(&self) -> &str {
        "Image"
    }

    fn icon(&self) -> Icon {
        Icon::Texture
    }

    fn is_full(&self) -> bool {
        true
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let mut settings = ctx.session.remove::<PaintSettings>().unwrap_or_default();
        let target = Target::find(
            ctx.world,
            ctx.selection,
            ctx.session,
            &settings,
            ctx.extensions,
        );
        match target {
            Ok(target) if target.image.is_ok() => self.image(ui, ctx, &mut settings, &target),
            Ok(_) => {
                let help = tr("Create a texture in the panel of the brush.");
                empty_state(ui, Icon::Texture, tr("No texture"), help);
            }
            Err(hint) => empty_state(ui, Icon::Texture, tr("No texture"), hint),
        }
        ctx.session.insert(settings);
    }
}

impl ImagePanel {
    /// The image, that the user can paint.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `settings` - What the user chose to paint with.
    /// * `target` - What is painted.
    fn image(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        settings: &mut PaintSettings,
        target: &Target,
    ) {
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let Some(assets) = ctx.world.resource::<Assets>() else {
            return;
        };
        let name = target.image.as_ref().ok();
        let Some((name, image)) = name.and_then(|it| Some((it, assets.get::<Image>(it)?))) else {
            return;
        };
        if !can_show(ui, image) {
            let help = tr("Paint it in the view of the scene.");
            return empty_state(ui, Icon::Texture, tr("The texture is too large"), help);
        }
        let place = self.view.follow(ui, &response, UVec2::from(image.size()));
        self.view.draw(ui, &place, &assets, Some(name));
        if !self.hides_uvs {
            self.draw_uvs(ui, &place, target, &assets);
        }
        drop(assets);
        let canvas = FlatCanvas {
            size: place.size,
            origin: place.origin,
            scale: place.scale,
        };
        if ctx.game == GameState::Stopped {
            let mut painting = ctx.session.remove::<Painting>().unwrap_or_default();
            let mut hand = Hand {
                place: Place::Image,
                world: ctx.world,
                commands: ctx.commands,
                extensions: ctx.extensions,
                settings,
                painting: &mut painting,
                target,
                response: &response,
            };
            hand.work(ui, &Flat(canvas), true);
            ctx.session.insert(painting);
        }
        self.controls(ui, area);
    }

    /// Draws the sides of the faces of the model over the image.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `place` - Where the image is on the screen.
    /// * `target` - What is painted.
    /// * `assets` - The files of the project that are loaded.
    fn draw_uvs(&mut self, ui: &Ui, place: &ImagePlace, target: &Target, assets: &Assets) {
        let meshes = target.meshes.iter();
        let meshes = meshes.filter_map(|name| assets.get_with_revision::<Mesh>(name));
        self.uvs.follow(&meshes.collect::<Vec<_>>());
        let painter = ui.painter_at(place.area);
        let line = Stroke::new(1.0, Color32::from_white_alpha(90));
        for ends in self.uvs.lines() {
            let ends = ends.map(|uv| place.on_screen(uv));
            if Rect::from_two_pos(ends[0], ends[1]).intersects(place.area) {
                painter.line_segment(ends, line);
            }
        }
    }

    /// The buttons at the top left of the image.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `area` - The place of the panel.
    fn controls(&mut self, ui: &mut Ui, area: Rect) {
        let place = Rect::from_min_size(area.min + vec2(10.0, 10.0), vec2(area.width(), 28.0));
        let layout = Layout::left_to_right(Align::Center);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
        let name = tr("Whole image");
        let button = tool_button(&mut ui, Icon::Restart, name, self.view.is_moved());
        if button.on_hover_text(name).clicked() {
            self.view.reset();
        }
        let name = tr("UV map");
        let button = tool_toggle(&mut ui, Icon::Grid, name, !self.hides_uvs);
        if button.on_hover_text(name).clicked() {
            self.hides_uvs = !self.hides_uvs;
        }
    }
}

/// The image in the panel.
struct Flat(FlatCanvas);

impl Shown for Flat {
    fn canvases<'a>(&self, surfaces: &'a mut Surfaces, _: &PaintSettings) -> Vec<&'a dyn Canvas> {
        vec![surfaces.flat(self.0)]
    }

    fn source_at(&self, _: &mut Surfaces, _: &PaintSettings, place: Vec2) -> Option<Source> {
        self.0.at(place).map(Source::Image)
    }

    fn place_of(&self, source: &Source) -> Option<Vec2> {
        match source {
            Source::Image(point) => Some(self.0.origin + *point * self.0.scale),
            Source::World(_) => None,
        }
    }

    fn selects_at(&self, _: Pos2) -> bool {
        false
    }
}
