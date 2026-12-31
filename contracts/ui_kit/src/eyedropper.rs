use crate::property::{draw_side_icon, side_area};
use crate::{Icon, Theme, size, tr, tr_with};
use egui::epaint::RectShape;
use egui::mutex::Mutex;
use egui::{
    Align2, Area, Color32, ColorImage, Context, CursorIcon, FontId, Id, Key, Modifiers, Order,
    Painter, Pos2, Rect, Response, Sense, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
    pos2, vec2,
};
use std::sync::{Arc, Weak};
use std::time::Duration;

/// Pixels of the window that the magnifier shows on each side of the one in the middle.
const AROUND: f32 = 5.0;
/// Size of one of these pixels.
const ZOOM: f32 = 10.0;
/// Between the pointer and the magnifier.
const DISTANCE: f32 = 16.0;
const CODE_HEIGHT: f32 = 24.0;
/// How many pictures of the window are asked for before giving up. A busy graphics card can miss one.
const TRIES: u32 = 3;
/// Between two looks at whether the picture is there. Nothing tells when it will never be.
const WAIT: Duration = Duration::from_millis(50);

/// What the window looked like when the eyedropper was taken.
type Picture = Arc<Mutex<Option<Arc<ColorImage>>>>;

/// Someone is looking for a color.
#[derive(Clone)]
struct Search {
    /// The field that gets the color.
    field: Id,
    picture: Picture,
    /// Dies with the request, once the picture is there or cannot be taken.
    request: Weak<()>,
    /// How many times the picture was asked for.
    tries: u32,
    /// Where the user clicked before the picture was there.
    click: Option<Pos2>,
    texture: Option<TextureHandle>,
    /// The last time the field was there.
    frame: u64,
}

/// A small button that takes the color of any pixel of the window. It shows up when the
/// pointer is over a field, or with the keyboard.
///
/// # Arguments
///
/// * `ui` - What the field is drawn in.
/// * `name` - What gets the color.
/// * `field` - The field that the button is in.
pub fn eyedropper(ui: &Ui, name: &str, field: Rect) -> Option<[u8; 3]> {
    let id = ui.scope_id().with(("eyedropper", name));
    if button(ui, id, name, field) {
        start(ui.ctx(), id);
    }
    let found = continue_search(ui, id)?;
    Some([found.r(), found.g(), found.b()])
}

/// Width of the button in its field.
pub fn eyedropper_width() -> f32 {
    size::GUTTER + 6.0
}

/// The button at the end of a field. Returns whether it was clicked.
///
/// It is there even while it is not drawn, for the keyboard to reach it.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the button.
/// * `name` - What gets the color.
/// * `field` - The field.
fn button(ui: &Ui, id: Id, name: &str, field: Rect) -> bool {
    let center = field.right_center() - vec2(eyedropper_width() / 2.0 + 2.0, 0.0);
    let area = Rect::from_center_size(center, Vec2::splat(size::GUTTER));
    let label = tr_with("Pick the color: {name}", &[("name", &name)]);
    let response = side_area(ui, id, area, &label);
    if ui.rect_contains_pointer(field) || response.has_focus() {
        draw_side_icon(ui, &response, Icon::Eyedropper);
    }
    response.on_hover_text(tr("Pick in the window")).clicked()
}

fn search_id() -> Id {
    Id::unique("ui_kit.eyedropper")
}

/// Asks for a picture of the window, to look for a color in it.
///
/// # Arguments
///
/// * `ctx` - The window.
/// * `field` - The id of the button, for the color to go to the right field.
fn start(ctx: &Context, field: Id) {
    let picture = Picture::default();
    let search = Search {
        field,
        request: ask(ctx, &picture),
        picture,
        tries: 1,
        click: None,
        texture: None,
        frame: ctx.cumulative_frame_nr(),
    };
    ctx.data_mut(|data| data.insert_temp(search_id(), search));
}

/// Asks for a picture of the window. It can come several frames later, or never.
///
/// # Arguments
///
/// * `ctx` - The window.
/// * `picture` - Where to put it.
fn ask(ctx: &Context, picture: &Picture) -> Weak<()> {
    let alive = Arc::new(());
    let request = Arc::downgrade(&alive);
    let (picture, window) = (picture.clone(), ctx.clone());
    ctx.request_screenshot(move |image| {
        *picture.lock() = Some(image);
        window.request_repaint();
        drop(alive);
    });
    request
}

/// Returns the color once it is found.
///
/// The search stops if the field went away in the middle of it, even if it is back.
///
/// # Arguments
///
/// * `ui` - What the field is drawn in.
/// * `field` - The id of the button that started the search.
fn continue_search(ui: &Ui, field: Id) -> Option<Color32> {
    let ctx = ui.ctx();
    let mut search = ctx.data(|data| data.get_temp::<Search>(search_id()))?;
    if search.field != field {
        return None;
    }
    let now = ctx.cumulative_frame_nr();
    let is_old = search.frame + 1 < now;
    if is_old || ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        stop(ctx);
        return None;
    }
    search.frame = now;
    match look(ui, &mut search) {
        Some(Look::Found(color)) => {
            stop(ctx);
            Some(color)
        }
        Some(Look::GivenUp) => {
            stop(ctx);
            None
        }
        None => {
            ctx.data_mut(|data| data.insert_temp(search_id(), search));
            None
        }
    }
}

/// Forgets the search.
///
/// # Arguments
///
/// * `ctx` - The window.
fn stop(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Search>(search_id()));
}

/// How a search ends.
enum Look {
    Found(Color32),
    GivenUp,
}

/// Covers the window with its own picture, so that nothing moves under the pointer. Until the
/// picture is there the cover shows nothing, but a click already counts. The request is read before
/// the picture, which can come in between.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `search` - What the user looks for.
fn look(ui: &Ui, search: &mut Search) -> Option<Look> {
    let ctx = ui.ctx();
    let is_asked = search.request.strong_count() > 0;
    let picture = search.picture.lock().clone();
    let is_missing = picture.is_none() && !is_asked;
    if is_missing && search.tries < TRIES {
        search.request = ask(ctx, &search.picture);
        search.tries += 1;
    }
    let is_failed = is_missing && search.request.strong_count() == 0;
    if picture.is_none() && !is_failed {
        ctx.request_repaint_after(WAIT);
    }
    let response = cover(ui, search, picture.as_ref(), is_failed);
    if response.secondary_clicked() || (is_failed && response.clicked()) {
        return Some(Look::GivenUp);
    }
    if response.clicked() {
        search.click = search.click.or(response.interact_pointer_pos());
    }
    let (picture, click) = (picture?, search.click?);
    Some(Look::Found(
        pixel_at(&picture, ctx.viewport_rect(), click).1,
    ))
}

/// Draws the picture over the whole window, with a magnifier under the pointer. Returns what the
/// user does on it.
///
/// # Arguments
///
/// * `ui` - Where the field is.
/// * `search` - What the user looks for.
/// * `picture` - The picture. `None` until it is there.
/// * `is_failed` - Whether the picture will never be there.
fn cover(
    ui: &Ui,
    search: &mut Search,
    picture: Option<&Arc<ColorImage>>,
    is_failed: bool,
) -> Response {
    let ctx = ui.ctx();
    let window = ctx.viewport_rect();
    let cover = Area::new(search_id())
        .order(Order::Foreground)
        .fixed_pos(window.min)
        .constrain(false)
        .fade_in(false);
    let cover = cover.show(ctx, |ui| {
        let (_, response) = ui.allocate_exact_size(window.size(), Sense::click());
        if let Some(picture) = picture {
            let texture = search.texture.get_or_insert_with(|| {
                let options = TextureOptions::NEAREST;
                ctx.load_texture("eyedropper", picture.clone(), options)
            });
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            let painter = ui.painter();
            painter.image(texture.id(), window, whole, Color32::WHITE);
            if let Some(pointer) = response.hover_pos() {
                let pixel = pixel_at(picture, window, pointer);
                magnifier(ui, texture, window, pointer, pixel);
            }
        }
        let cursor = match (picture, is_failed) {
            (Some(_), _) => CursorIcon::Crosshair,
            (None, false) => CursorIcon::Progress,
            (None, true) => CursorIcon::NotAllowed,
        };
        let response = response.on_hover_cursor(cursor);
        match is_failed {
            true => response.on_hover_text_at_pointer(tr("The window could not be read")),
            false => response,
        }
    });
    ctx.move_to_top(cover.response.layer_id);
    cover.inner
}

/// The pixel of the picture under a point of the window, and its color.
///
/// # Arguments
///
/// * `picture` - The picture of the window.
/// * `window` - The area of the window.
/// * `point` - The point.
fn pixel_at(picture: &ColorImage, window: Rect, point: Pos2) -> ([usize; 2], Color32) {
    let place = (point - window.min) / window.size();
    let along = |place: f32, count: usize| {
        let pixel = (place * count as f32).max(0.0) as usize;
        pixel.min(count.saturating_sub(1))
    };
    let [width, height] = picture.resolution();
    let pixel = [along(place.x, width), along(place.y, height)];
    (pixel, picture[(pixel[0], pixel[1])])
}

/// The pixels around the pointer, and the code of the one that a click takes.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `texture` - The picture of the window.
/// * `window` - The area of the window.
/// * `pointer` - Where the mouse is.
/// * `pixel` - The pixel that a click takes.
/// * `color` - Its color.
fn magnifier(
    ui: &Ui,
    texture: &TextureHandle,
    window: Rect,
    pointer: Pos2,
    (pixel, color): ([usize; 2], Color32),
) {
    let theme = Theme::of(ui);
    let painter = ui.painter();
    let area = magnifier_area(window, pointer);
    let lens = area.with_max_y(area.bottom() - CODE_HEIGHT);
    painter.rect_filled(area, 10.0, theme.menu);
    painter.add(lens_shape(texture, lens, pixel));
    let middle = Rect::from_center_size(lens.center(), Vec2::splat(ZOOM));
    painter.rect_stroke(middle, 0.0, (1.0, Color32::BLACK), StrokeKind::Outside);
    painter.rect_stroke(middle, 0.0, (1.0, Color32::WHITE), StrokeKind::Inside);
    painter.rect_stroke(area, 10.0, (1.0, theme.outline), StrokeKind::Inside);
    code(painter, area.with_min_y(lens.bottom()), color, theme.text);
}

/// Where to draw the magnifier: beside the pointer, on the side where there is room.
///
/// # Arguments
///
/// * `window` - The area of the window.
/// * `pointer` - Where the mouse is.
fn magnifier_area(window: Rect, pointer: Pos2) -> Rect {
    let side = (AROUND * 2.0 + 1.0) * ZOOM;
    let space = vec2(side, side + CODE_HEIGHT);
    let along = |pointer: f32, space: f32, end: f32| {
        let after = pointer + DISTANCE;
        match after + space <= end {
            true => after,
            false => pointer - DISTANCE - space,
        }
    };
    let corner = pos2(
        along(pointer.x, space.x, window.right()),
        along(pointer.y, space.y, window.bottom()),
    );
    Rect::from_min_size(corner, space)
}

/// The part of the picture around a pixel, enlarged.
///
/// # Arguments
///
/// * `texture` - The picture of the window.
/// * `lens` - Where to draw it.
/// * `x` - The column of the pixel.
/// * `y` - The row of the pixel.
fn lens_shape(texture: &TextureHandle, lens: Rect, [x, y]: [usize; 2]) -> RectShape {
    let whole = texture.resolution_vec2();
    let first = vec2(x as f32 - AROUND, y as f32 - AROUND) / whole;
    let shown = Vec2::splat(AROUND * 2.0 + 1.0) / whole;
    let seen = Rect::from_min_size(first.to_pos2(), shown);
    RectShape::filled(lens, 10.0, Color32::WHITE).with_texture(texture.id(), seen)
}

/// Writes the code of a color.
///
/// # Arguments
///
/// * `painter` - What draws.
/// * `area` - Where to write.
/// * `color` - The color.
/// * `ink` - The color of the text.
fn code(painter: &Painter, area: Rect, color: Color32, ink: Color32) {
    let text = crate::color::color_code([color.r(), color.g(), color.b()]);
    let font = FontId::monospace(11.0);
    painter.text(area.center(), Align2::CENTER_CENTER, text, font, ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, RawInput};

    const WINDOW: Rect = Rect::from_min_max(Pos2::ZERO, pos2(800.0, 600.0));

    /// A pointer can be on the very edge.
    #[test]
    fn a_point_is_found_on_a_dense_screen() {
        let mut picture = ColorImage::filled([1600, 1200], Color32::BLACK);
        picture[(1599, 0)] = Color32::RED;
        let found = pixel_at(&picture, WINDOW, pos2(799.6, 0.2));
        assert_eq!(found, ([1599, 0], Color32::RED));
        let found = pixel_at(&picture, WINDOW, WINDOW.max);
        assert_eq!(found, ([1599, 1199], Color32::BLACK));
    }

    #[test]
    fn the_magnifier_stays_in_the_window() {
        for point in [WINDOW.min, WINDOW.center(), WINDOW.max] {
            let area = magnifier_area(WINDOW, point);
            assert!(WINDOW.contains_rect(area), "{area:?}");
            assert!(!area.contains(point));
        }
    }

    #[test]
    fn the_button_can_be_reached_with_the_keyboard() {
        let ctx = Context::default();
        crate::install(&ctx);
        let mut was_reached = false;
        for index in 0..8 {
            let tab = Event::Key {
                key: Key::Tab,
                physical_key: None,
                pressed: index % 2 == 0,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let input = RawInput {
                events: vec![tab],
                ..RawInput::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                crate::color(ui, "Color", [1, 2, 3]);
                let id = ui.scope_id().with(("eyedropper", "Color"));
                was_reached |= ui.memory(|memory| memory.has_focus(id));
            });
            output.textures_delta.clear();
        }
        assert!(was_reached);
    }
}
