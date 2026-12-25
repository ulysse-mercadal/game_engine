use crate::hand::{Hand, Painting, Place, Shown, to_vec};
use crate::settings::{PaintSettings, Source};
use crate::surface::Surfaces;
use crate::target::Target;
use crate::uv_lines::UvLines;
use editor_api::egui::{
    self, Align, Color32, ColorImage, Context, Key, Layout, PointerButton, Pos2, Rect, Response,
    Sense, Stroke, TextureHandle, TextureOptions, Ui, UiBuilder, pos2, vec2,
};
use editor_api::ui_kit::{Icon, Theme, empty_state, tool_button, tool_toggle, tr};
use editor_api::{GameState, Panel, PanelContext, is_shortcut_pressed};
use engine_api::Assets;
use glam::{UVec2, Vec2};
use paint_types::{Canvas, FlatCanvas};
use scene_types::{Area, Image, Mesh};
use std::ops::RangeInclusive;

/// Points for a pixel of the image.
const ZOOM: RangeInclusive<f32> = 0.02..=64.0;
/// Around an image that fills the panel.
const MARGIN: f32 = 16.0;
/// Side of the squares behind what is transparent, in points.
const SQUARE: f32 = 8.0;

/// The texture that is painted, flat.
#[derive(Default)]
pub struct ImagePanel {
    /// `None` until the user moves it: the image then fills the panel.
    view: Option<FlatView>,
    shown: Option<ShownImage>,
    squares: Option<TextureHandle>,
    hides_uvs: bool,
    uvs: UvLines,
}

#[derive(Clone, Copy, PartialEq)]
struct FlatView {
    /// Of the top left of the image, from the center of the panel.
    offset: Vec2,
    scale: f32,
}

/// An image on the graphics card, for the window.
struct ShownImage {
    name: String,
    origin: u64,
    edits: u64,
    texture: TextureHandle,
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
        let target = Target::find(ctx.world, ctx.selection, &settings, ctx.extensions);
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
    fn image(
        &mut self,
        ui: &mut Ui,
        ctx: &mut PanelContext,
        settings: &mut PaintSettings,
        target: &Target,
    ) {
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let assets = ctx.world.resource::<Assets>();
        let image = target.image.as_ref().ok().zip(assets.as_ref());
        let image = image.and_then(|(name, assets)| {
            let origin = assets.origin::<Image>(name)?;
            Some((name, origin, assets.get::<Image>(name)?))
        });
        let Some((name, origin, image)) = image else {
            return;
        };
        let largest = ui.input(|input| input.max_texture_side) as u32;
        if image.size().into_iter().any(|side| side > largest) {
            let help = tr("Paint it in the view of the scene.");
            return empty_state(ui, Icon::Texture, tr("The texture is too large"), help);
        }
        self.follow(ui.ctx(), name, origin, image);
        let size = UVec2::from(image.size());
        self.navigate(ui, &response, size);
        let view = self.view.unwrap_or_else(|| FlatView::fit(size, area));
        let canvas = view.canvas(size, area);
        self.draw(ui, area, &canvas);
        if !self.hides_uvs {
            self.draw_uvs(ui, area, &canvas, target, assets.as_deref());
        }
        drop(assets);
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

    /// Sends the image to the graphics card, or only what changed.
    fn follow(&mut self, ctx: &Context, name: &str, origin: u64, image: &Image) {
        let is_same = |shown: &&mut ShownImage| shown.name == name && shown.origin == origin;
        let shown = self.shown.as_mut().filter(is_same);
        let options = TextureOptions::LINEAR;
        let options = TextureOptions {
            magnification: egui::TextureFilter::Nearest,
            ..options
        };
        let whole = Area {
            min: [0, 0],
            size: image.size(),
        };
        let Some(shown) = shown else {
            let texture = ctx.load_texture("paint.image", to_picture(image, whole), options);
            self.shown = Some(ShownImage {
                name: name.to_owned(),
                origin,
                edits: image.edits(),
                texture,
            });
            return;
        };
        match image.changes_since(shown.edits) {
            Some(changes) => {
                for area in changes {
                    let place = area.min.map(|it| it as usize);
                    let picture = to_picture(image, area);
                    shown.texture.set_partial(place, picture, options);
                }
            }
            None => shown.texture.set(to_picture(image, whole), options),
        }
        shown.edits = image.edits();
    }

    fn navigate(&mut self, ui: &Ui, response: &Response, size: UVec2) {
        let area = response.rect;
        let is_held = |button| response.dragged_by(button);
        let (is_alt, scroll, zoom) = ui.input(|input| {
            (
                input.modifiers.alt,
                input.smooth_scroll_delta(),
                input.zoom_delta(),
            )
        });
        let mut view = self.view.unwrap_or_else(|| FlatView::fit(size, area));
        let old = view;
        let is_moving = is_held(PointerButton::Middle)
            || is_held(PointerButton::Secondary)
            || (is_alt && is_held(PointerButton::Primary));
        if is_moving {
            view.offset += to_vec(response.drag_delta().to_pos2());
        }
        if let Some(pointer) = response.hover_pos() {
            let factor = zoom * (scroll.y / 200.0).exp();
            view.zoom(factor, to_vec(pointer) - to_vec(area.center()));
            if is_shortcut_pressed(ui, Key::Home) {
                self.view = None;
                return;
            }
        }
        if view != old {
            self.view = Some(view);
        }
    }

    fn draw(&mut self, ui: &Ui, area: Rect, canvas: &FlatCanvas) {
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, Theme::of(ui).field);
        let Some(shown) = &self.shown else {
            return;
        };
        let place = place_of(canvas);
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let squares = self.squares.get_or_insert_with(|| {
            let shades = [70, 95, 95, 70].map(Color32::from_gray);
            let picture = ColorImage::new([2, 2], shades.to_vec());
            let options = TextureOptions::NEAREST_REPEAT;
            ui.ctx().load_texture("paint.squares", picture, options)
        });
        let count = place.size() / (2.0 * SQUARE);
        let repeated = Rect::from_min_size(Pos2::ZERO, count);
        painter.image(squares.id(), place, repeated, Color32::WHITE);
        painter.image(shown.texture.id(), place, whole, Color32::WHITE);
    }

    fn draw_uvs(
        &mut self,
        ui: &Ui,
        area: Rect,
        canvas: &FlatCanvas,
        target: &Target,
        assets: Option<&Assets>,
    ) {
        let name = &target.instance.mesh;
        let mesh = assets.and_then(|assets| assets.get_with_revision::<Mesh>(name));
        let Some((mesh, revision)) = mesh else {
            return;
        };
        self.uvs.follow(name, revision, mesh);
        let painter = ui.painter_at(area);
        let line = Stroke::new(1.0, Color32::from_white_alpha(90));
        let size = canvas.size.as_vec2() * canvas.scale;
        for ends in self.uvs.lines() {
            let ends = ends.map(|uv| canvas.origin + uv * size);
            let ends = ends.map(|end| pos2(end.x, end.y));
            if Rect::from_two_pos(ends[0], ends[1]).intersects(area) {
                painter.line_segment(ends, line);
            }
        }
    }

    /// The buttons at the top left of the image.
    fn controls(&mut self, ui: &mut Ui, area: Rect) {
        let place = Rect::from_min_size(area.min + vec2(10.0, 10.0), vec2(area.width(), 28.0));
        let layout = Layout::left_to_right(Align::Center);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
        let name = tr("Whole image");
        let button = tool_button(&mut ui, Icon::Restart, name, self.view.is_some());
        if button.on_hover_text(name).clicked() {
            self.view = None;
        }
        let name = tr("UV map");
        let button = tool_toggle(&mut ui, Icon::Grid, name, !self.hides_uvs);
        if button.on_hover_text(name).clicked() {
            self.hides_uvs = !self.hides_uvs;
        }
    }
}

impl FlatView {
    /// Shows the whole image.
    fn fit(size: UVec2, area: Rect) -> Self {
        let size = size.as_vec2();
        let room = Vec2::new(area.width(), area.height()) - 2.0 * MARGIN;
        let scale = (room / size).min_element();
        let scale = scale.clamp(*ZOOM.start(), *ZOOM.end());
        Self {
            offset: -size * scale / 2.0,
            scale,
        }
    }

    /// Keeps what is at a place, which starts from the center of the panel.
    fn zoom(&mut self, factor: f32, place: Vec2) {
        let scale = (self.scale * factor).clamp(*ZOOM.start(), *ZOOM.end());
        self.offset = place + (self.offset - place) * scale / self.scale;
        self.scale = scale;
    }

    fn canvas(&self, size: UVec2, area: Rect) -> FlatCanvas {
        FlatCanvas {
            size,
            origin: to_vec(area.center()) + self.offset,
            scale: self.scale,
        }
    }
}

fn place_of(canvas: &FlatCanvas) -> Rect {
    let size = canvas.size.as_vec2() * canvas.scale;
    let min = pos2(canvas.origin.x, canvas.origin.y);
    Rect::from_min_size(min, vec2(size.x, size.y))
}

fn to_picture(image: &Image, area: Area) -> ColorImage {
    let size = area.size.map(|side| side as usize);
    ColorImage::from_rgba_unmultiplied(size, &image.copy(area))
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

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::from_min_max(pos2(100.0, 0.0), pos2(300.0, 100.0));

    #[test]
    fn a_new_image_fills_the_panel() {
        let size = UVec2::new(1000, 200);
        let place = place_of(&FlatView::fit(size, AREA).canvas(size, AREA));
        assert!((place.width() - 168.0).abs() < 0.01);
        assert!(place.center().distance(AREA.center()) < 0.01);
    }

    #[test]
    fn the_pixel_under_the_mouse_stays_there() {
        let size = UVec2::splat(64);
        let mut view = FlatView::fit(size, AREA);
        let mouse = Vec2::new(170.0, 40.0);
        let before = view.canvas(size, AREA).at(mouse).unwrap();
        view.zoom(3.0, mouse - to_vec(AREA.center()));
        let after = view.canvas(size, AREA).at(mouse).unwrap();
        assert!(before.distance(after) < 1e-3);
        view.zoom(1e9, Vec2::ZERO);
        assert_eq!(view.scale, *ZOOM.end());
    }
}
