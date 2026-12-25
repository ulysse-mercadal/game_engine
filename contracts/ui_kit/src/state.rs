use crate::paint::{line_text, pill, text_width};
use crate::{Icon, Theme, fonts, size};
use egui::{
    Align, Align2, Color32, FontId, Frame, Label, Layout, Margin, Pos2, Rect, RichText, ScrollArea,
    Ui, UiBuilder, vec2,
};

const DETAILS_MARGIN: i8 = 9;

/// Fills a panel that has nothing to show.
///
/// # Arguments
///
/// * `ui` - The panel.
/// * `icon` - The icon above the text.
/// * `title` - What is missing.
/// * `help` - What the user can do.
pub fn empty_state(ui: &mut Ui, icon: Icon, title: &str, help: &str) {
    let theme = Theme::of(ui);
    let area = ui.available_rect_before_wrap();
    let width = area.width().min(216.0);
    let place = Rect::from_center_size(area.center(), vec2(width, 100.0));
    icon.paint(ui, place.center_top() + vec2(0.0, 10.0), 22.0, theme.muted);
    let texts = place.with_min_y(place.top() + 28.0);
    let layout = Layout::top_down(Align::Center);
    let mut inside = ui.new_child(UiBuilder::new().max_rect(texts).layout(layout));
    let title = RichText::new(title).font(fonts::semibold(13.0));
    inside.label(title.color(theme.text));
    inside.label(RichText::new(help).color(theme.muted));
}

/// A small text that helps.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `text` - The text.
pub fn caption(ui: &mut Ui, text: &str) {
    let color = Theme::of(ui).muted;
    ui.label(RichText::new(text).small().color(color));
}

/// A field that has nothing to change yet, with the reason in it.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `text` - In the language of the user.
pub fn placeholder(ui: &mut Ui, text: &str) {
    let theme = Theme::of(ui);
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), size::FIELD));
    pill(ui, area, theme.disabled_fill);
    let inside = area.shrink2(vec2(12.0, 0.0));
    let font = FontId::proportional(11.5);
    line_text(ui, inside, text, font, theme.muted, Align2::LEFT_CENTER);
}

/// Shows what a program says about an error. It can be selected and copied, and scrolls
/// when there is not enough room.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `text` - The text.
/// * `room` - The most height that it takes.
pub fn error_details(ui: &mut Ui, text: &str, room: f32) {
    let theme = Theme::of(ui);
    let frame = Frame::new()
        .fill(theme.field)
        .corner_radius(13)
        .inner_margin(Margin::symmetric(14, DETAILS_MARGIN));
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let text = RichText::new(text).monospace().color(theme.secondary);
        let label = Label::new(text).wrap().selectable(true);
        let height = room - 2.0 * f32::from(DETAILS_MARGIN);
        let area = ScrollArea::vertical().max_height(height);
        area.show(ui, |ui| ui.add(label));
    });
}

/// A short text in a shape, such as a count. Returns the place that it takes.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `left` - The middle of its left side.
/// * `text` - The text.
/// * `ink` - The color of the text.
/// * `fill` - The color of the shape.
pub fn badge(ui: &Ui, left: Pos2, text: &str, ink: Color32, fill: Color32) -> Rect {
    let font: FontId = fonts::semibold(11.0);
    let width = (text_width(ui, text, font.clone()) + 12.0).max(18.0);
    let area = Rect::from_min_size(left - vec2(0.0, 8.0), vec2(width, 16.0));
    pill(ui, area, fill);
    line_text(ui, area, text, font, ink, Align2::CENTER_CENTER);
    area
}
