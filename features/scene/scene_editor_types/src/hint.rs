use editor_api::egui::{Color32, Frame, Margin, Rect, RichText, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Theme, semibold};

/// Tells what a tool is doing, at the bottom of the view.
///
/// # Arguments
///
/// * `ui` - What draws it.
/// * `area` - The whole view.
/// * `text` - What happens.
/// * `help` - What the user can do next.
/// * `ink` - The color of `help`, for errors to be seen.
pub fn view_hint(ui: &mut Ui, area: Rect, text: &str, help: &str, ink: Color32) {
    let theme = Theme::of(ui);
    let space = vec2(area.width() - 20.0, 26.0);
    let place = Rect::from_min_size(area.left_bottom() + vec2(10.0, -36.0), space);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(place));
    let frame = Frame::new()
        .fill(theme.panel)
        .corner_radius(13)
        .inner_margin(Margin::symmetric(12, 5));
    frame.show(&mut ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(text).font(semibold(12.0)).color(theme.text));
            ui.label(RichText::new(help).size(12.0).color(ink));
        });
    });
}
