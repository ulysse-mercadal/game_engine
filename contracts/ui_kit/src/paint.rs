use crate::{Theme, fonts};
use egui::emath::GuiRounding;
use egui::epaint::RectShape;
use egui::epaint::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Color32, FontId, Galley, Rect, Response, Stroke, StrokeKind, TextureId, Ui, pos2,
};

/// Where a text was drawn, and whether all of it fits.
pub struct Truncated {
    pub area: Rect,
    pub is_cut: bool,
}

/// Half of the height of a capital letter, for a font of size 1. Close enough for each of
/// the fonts.
const HALF_CAPITAL: f32 = 0.36;

/// Where to put the top of a line for its capital letters and digits to be around a height.
/// Texts side by side are then on the same line, even with different fonts.
///
/// `middle` and half of the height of a capital letter are rounded one after the other. If
/// their sum was rounded, two sizes of text could go to different pixels.
///
/// # Arguments
///
/// * `ui` - Where it will be drawn.
/// * `line` - The line.
/// * `middle` - The height, in the window.
pub fn line_top(ui: &Ui, line: &Galley, middle: f32) -> f32 {
    let first = line.rows.first();
    let glyph = first.and_then(|row| Some((row, row.glyphs.first()?)));
    let (Some((row, glyph)), Some(section)) = (glyph, line.job.sections.first()) else {
        return middle - line.size().y / 2.0;
    };
    let half = HALF_CAPITAL * section.format.font_id.size;
    let scale = ui.pixels_per_point();
    let baseline = middle.round_to_pixels(scale) + half.round_to_pixels(scale);
    baseline - row.pos.y - glyph.pos.y
}

/// Draws a text on one line in the middle of the height of an area. Its end is replaced
/// by "…" if there is not enough room.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - Where to write.
/// * `text` - The text.
/// * `font` - Its font.
/// * `color` - Its color.
/// * `align` - Which side of the area it is on.
pub fn line_text(
    ui: &Ui,
    area: Rect,
    text: &str,
    font: FontId,
    color: Color32,
    align: Align2,
) -> Truncated {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat::simple(font, color));
    job.wrap.max_width = area.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let place = align.align_size_within_rect(galley.size(), area);
    let top = line_top(ui, &galley, area.center().y);
    let place = Rect::from_min_size(pos2(place.left(), top), place.size());
    let is_cut = galley.elided;
    ui.painter().galley(place.min, galley, color);
    Truncated {
        area: place,
        is_cut,
    }
}

/// How wide a text is on one line.
///
/// # Arguments
///
/// * `ui` - Where it will be drawn.
/// * `text` - The text.
/// * `font` - Its font.
pub fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    let layout = |painter: &egui::Painter| {
        painter
            .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
            .x
    };
    layout(ui.painter())
}

/// A shape as round as its height allows.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The shape.
/// * `fill` - Its color.
pub fn pill(ui: &Ui, area: Rect, fill: Color32) {
    ui.painter().rect_filled(area, radius(area), fill);
}

/// Draws the outline of a shape as round as its height allows.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The shape.
/// * `stroke` - The width and the color of the line.
pub fn outline(ui: &Ui, area: Rect, stroke: impl Into<Stroke>) {
    let (radius, stroke) = (radius(area), stroke.into());
    ui.painter()
        .rect_stroke(area, radius, stroke, StrokeKind::Inside);
}

/// Draws a line around a button that was reached with the keyboard.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The button.
/// * `response` - What the user does with it.
pub fn focus_ring(ui: &Ui, area: Rect, response: &Response) {
    if response.has_focus() {
        let area = area.expand(3.0);
        outline(ui, area, Theme::of(ui).focus());
    }
}

/// Draws the background of a control that is not being edited.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The control.
/// * `response` - What the user does with it.
pub fn field(ui: &Ui, area: Rect, response: &Response) {
    let theme = Theme::of(ui);
    if !ui.is_enabled() {
        pill(ui, area, theme.disabled_fill);
    } else if response.hovered() || response.dragged() {
        pill(ui, area, theme.field_hover);
        outline(ui, area, (1.0, theme.outline));
    } else {
        pill(ui, area, theme.field);
    }
}

/// Draws the background of a control where the user writes.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The control.
/// * `is_refused` - Whether what is written is wrong.
pub fn input(ui: &Ui, area: Rect, is_refused: bool) {
    let theme = Theme::of(ui);
    pill(ui, area, theme.input);
    match is_refused {
        true => outline(ui, area, (1.0, theme.error)),
        false => outline(ui, area, theme.focus()),
    }
}

/// Color of the main text of a control.
///
/// # Arguments
///
/// * `ui` - Where the control is.
pub fn ink(ui: &Ui) -> Color32 {
    let theme = Theme::of(ui);
    match ui.is_enabled() {
        true => theme.text,
        false => theme.disabled,
    }
}

/// Writes a text with the weight of a button.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - Where to write.
/// * `text` - The text.
/// * `color` - Its color.
pub fn strong(ui: &Ui, area: Rect, text: &str, color: Color32) -> Truncated {
    let font = fonts::semibold(12.0);
    line_text(ui, area, text, font, color, Align2::LEFT_CENTER)
}

/// How round the corners are for the sides to be half circles.
///
/// # Arguments
///
/// * `area` - The shape.
fn radius(area: Rect) -> f32 {
    area.height() / 2.0
}

/// A whole picture with round corners.
///
/// # Arguments
///
/// * `picture` - The picture.
/// * `place` - Where to draw it.
/// * `radius` - How round the corners are.
pub(crate) fn image_shape(picture: TextureId, place: Rect, radius: f32) -> RectShape {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    RectShape::filled(place, radius, Color32::WHITE).with_texture(picture, whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fonts are there from the second frame.
    #[test]
    fn texts_side_by_side_are_on_the_same_line() {
        let ctx = egui::Context::default();
        crate::install(&ctx);
        let baseline = |ui: &Ui, font: FontId, middle: f32| {
            let painter = ui.painter();
            let line = painter.layout_no_wrap("X0".to_owned(), font, Color32::WHITE);
            let row = &line.rows[0];
            line_top(ui, &line, middle) + row.pos.y + row.glyphs[0].pos.y
        };
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                for middle in [20.0, 20.3, 20.5, 20.8] {
                    let label = baseline(ui, FontId::proportional(12.0), middle);
                    let letter = baseline(ui, fonts::semibold(11.0), middle);
                    let number = baseline(ui, FontId::monospace(11.0), middle);
                    assert_eq!([label, letter], [number, number]);
                    assert_eq!(number.fract(), 0.0);
                }
            });
            output.textures_delta.clear();
        }
    }
}
