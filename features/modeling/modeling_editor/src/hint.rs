use crate::motion::Motion;
use editor_api::egui::{Frame, Margin, Rect, RichText, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{Theme, semibold, tr, view};
use glam::Affine3A;
use scene_editor_types::ToolContext;

/// Tells what happens at the bottom of the view, and draws the axis that is held.
pub fn show_motion(
    ui: &mut Ui,
    ctx: &ToolContext,
    motion: &Motion,
    label: &'static str,
    place: &Affine3A,
    error: Option<&str>,
) {
    const NAMES: [&str; 3] = ["X", "Y", "Z"];
    let area = ctx.view.rect;
    let painter = ui.painter_at(area);
    let mut text = tr(label).to_owned();
    for (axis, line) in motion.held_axes(place) {
        text = format!("{text}  {}", NAMES[axis]);
        if let Some(line) = ctx.projection.line(line) {
            painter.line_segment(line, (1.0, view::AXES[axis]));
        }
    }
    if !motion.typed().is_empty() {
        text = format!("{text}  {}", motion.typed());
    }
    let theme = Theme::of(ui);
    let help = tr("Click to accept, right click to cancel");
    let (second, ink) = match error {
        Some(error) => (error, theme.error),
        None => (help, theme.muted),
    };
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
            ui.label(RichText::new(second).size(12.0).color(ink));
        });
    });
}
