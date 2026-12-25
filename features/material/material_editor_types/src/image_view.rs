use editor_api::egui::{
    self, Color32, ColorImage, Context, Key, PointerButton, Pos2, Rect, Response, TextureHandle,
    TextureId, TextureOptions, Ui, pos2,
};
use editor_api::is_shortcut_pressed;
use editor_api::ui_kit::Theme;
use engine_api::Assets;
use glam::{UVec2, Vec2};
use scene_types::{Area, Image};
use std::ops::RangeInclusive;

/// Points for a pixel of the image.
const ZOOM: RangeInclusive<f32> = 0.02..=64.0;
/// Around an image that fills the panel.
const MARGIN: f32 = 16.0;
/// Side of the squares behind what is transparent, in points.
const SQUARE: f32 = 8.0;

/// An image shown flat, that the user can slide and look at closely.
#[derive(Default)]
pub struct ImageView {
    /// `None` until the user moves it: the image then fills the panel.
    view: Option<FlatView>,
    shown: Option<ShownImage>,
    squares: Option<TextureHandle>,
}

/// Where an image is on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImagePlace {
    /// What shows it.
    pub area: Rect,
    /// In pixels.
    pub size: UVec2,
    /// Its top left.
    pub origin: Vec2,
    /// Points for a pixel of the image.
    pub scale: f32,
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

impl ImagePlace {
    /// The whole image.
    pub fn rect(&self) -> Rect {
        Rect::from_min_max(self.on_screen(Vec2::ZERO), self.on_screen(Vec2::ONE))
    }

    /// Where texture coordinates are.
    ///
    /// # Arguments
    ///
    /// * `uv` - Texture coordinates.
    pub fn on_screen(&self, uv: Vec2) -> Pos2 {
        let place = self.origin + uv * self.size.as_vec2() * self.scale;
        pos2(place.x, place.y)
    }

    /// The texture coordinates of a place.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    pub fn uv(&self, place: Pos2) -> Vec2 {
        (to_vec(place) - self.origin) / self.scale / self.size.as_vec2()
    }
}

impl ImageView {
    /// Whether the user moved it.
    pub fn is_moved(&self) -> bool {
        self.view.is_some()
    }

    /// Shows the whole image again.
    pub fn reset(&mut self) {
        self.view = None;
    }

    /// Follows the mouse: the middle and right buttons slide the image, the wheel makes it larger,
    /// and Home shows all of it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `response` - The place of the panel.
    /// * `size` - The size of the image, in pixels.
    pub fn follow(&mut self, ui: &Ui, response: &Response, size: UVec2) -> ImagePlace {
        let area = response.rect;
        self.navigate(ui, response, size);
        let view = self.view.unwrap_or_else(|| FlatView::fit(size, area));
        view.place(size, area)
    }

    /// Draws an image of the project behind what the panel shows. Without a name, only squares
    /// show where it would be.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `place` - Where the image is on the screen.
    /// * `assets` - The files of the project that are loaded.
    /// * `name` - The image, if there is one.
    pub fn draw(&mut self, ui: &Ui, place: &ImagePlace, assets: &Assets, name: Option<&str>) {
        let painter = ui.painter_at(place.area);
        painter.rect_filled(place.area, 0.0, Theme::of(ui).field);
        let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let squares = self.squares.get_or_insert_with(|| {
            let shades = [70, 95, 95, 70].map(Color32::from_gray);
            let picture = ColorImage::new([2, 2], shades.to_vec());
            let options = TextureOptions::NEAREST_REPEAT;
            let name = "image_view.squares";
            ui.ctx().load_texture(name, picture, options)
        });
        let count = place.rect().size() / (2.0 * SQUARE);
        let repeated = Rect::from_min_size(Pos2::ZERO, count);
        painter.image(squares.id(), place.rect(), repeated, Color32::WHITE);
        let image = name.and_then(|name| {
            let origin = assets.origin::<Image>(name)?;
            Some((name, origin, assets.get::<Image>(name)?))
        });
        if let Some((name, origin, image)) = image.filter(|(.., image)| can_show(ui, image)) {
            let texture = self.load(ui.ctx(), name, origin, image);
            painter.image(texture, place.rect(), whole, Color32::WHITE);
        }
    }

    /// Sends the image to the graphics card, or only what changed.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    /// * `name` - The image, by name.
    /// * `origin` - See [`Assets::origin`].
    /// * `image` - The image.
    fn load(&mut self, ctx: &Context, name: &str, origin: u64, image: &Image) -> TextureId {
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
            let picture = to_picture(image, whole);
            let texture = ctx.load_texture("image_view.image", picture, options);
            let id = texture.id();
            self.shown = Some(ShownImage {
                name: name.to_owned(),
                origin,
                edits: image.edits(),
                texture,
            });
            return id;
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
        shown.texture.id()
    }

    /// Moves the image and makes it larger, as the mouse asks for.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is drawn.
    /// * `response` - The place of the panel.
    /// * `size` - The size of the image, in pixels.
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
}

/// Whether the graphics card can show an image to the window at once.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `image` - The image.
pub fn can_show(ui: &Ui, image: &Image) -> bool {
    let largest = ui.input(|input| input.max_texture_side) as u32;
    image.size().into_iter().all(|side| side <= largest)
}

/// The same place, for calculations.
///
/// # Arguments
///
/// * `place` - On the screen.
fn to_vec(place: Pos2) -> Vec2 {
    Vec2::new(place.x, place.y)
}

impl FlatView {
    /// Shows the whole image.
    ///
    /// # Arguments
    ///
    /// * `size` - The size of the image, in pixels.
    /// * `area` - The place of the panel.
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

    /// Makes the image larger or smaller around a place.
    ///
    /// # Arguments
    ///
    /// * `factor` - How many times larger.
    /// * `place` - What stays there, from the center of the panel.
    fn zoom(&mut self, factor: f32, place: Vec2) {
        let scale = (self.scale * factor).clamp(*ZOOM.start(), *ZOOM.end());
        self.offset = place + (self.offset - place) * scale / self.scale;
        self.scale = scale;
    }

    /// Where the image is on the screen.
    ///
    /// # Arguments
    ///
    /// * `size` - The size of the image, in pixels.
    /// * `area` - The place of the panel.
    fn place(&self, size: UVec2, area: Rect) -> ImagePlace {
        ImagePlace {
            area,
            size,
            origin: to_vec(area.center()) + self.offset,
            scale: self.scale,
        }
    }
}

/// A part of an image, for the graphics card.
///
/// # Arguments
///
/// * `image` - The image.
/// * `area` - The part to copy.
fn to_picture(image: &Image, area: Area) -> ColorImage {
    let size = area.size.map(|side| side as usize);
    ColorImage::from_rgba_unmultiplied(size, &image.copy(area))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::from_min_max(pos2(100.0, 0.0), pos2(300.0, 100.0));

    #[test]
    fn a_new_image_fills_the_panel() {
        let size = UVec2::new(1000, 200);
        let place = FlatView::fit(size, AREA).place(size, AREA).rect();
        assert!((place.width() - 168.0).abs() < 0.01);
        assert!(place.center().distance(AREA.center()) < 0.01);
    }

    #[test]
    fn the_pixel_under_the_mouse_stays_there() {
        let size = UVec2::splat(64);
        let mut view = FlatView::fit(size, AREA);
        let mouse = Vec2::new(170.0, 40.0);
        let before = view.place(size, AREA).uv(pos2(mouse.x, mouse.y));
        view.zoom(3.0, mouse - to_vec(AREA.center()));
        let after = view.place(size, AREA).uv(pos2(mouse.x, mouse.y));
        assert!(before.distance(after) < 1e-5);
        view.zoom(1e9, Vec2::ZERO);
        assert_eq!(view.scale, *ZOOM.end());
    }
}
