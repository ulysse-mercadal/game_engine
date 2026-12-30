use crate::paint::{focus_ring, line_text, outline, pill};
use crate::{Theme, size};
use egui::{Align2, FontId, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo, vec2};

/// A box to check, with its name in a tooltip. Returns whether it was clicked. The
/// caller changes the value.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What the box is for.
/// * `is_checked` - Whether it is checked. `None` if several things differ.
pub fn check_box(ui: &mut Ui, name: &str, is_checked: impl Into<Option<bool>>) -> bool {
    let (area, response) = ui.allocate_exact_size(Vec2::splat(size::CHECK_BOX), Sense::click());
    draw(ui, area, &response, name, is_checked.into());
    response.on_hover_text(name).clicked()
}

/// A box alone in a field, where everything around reacts to the mouse too. Returns
/// whether it was clicked. The caller changes the value.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What the box is for.
/// * `is_checked` - Whether it is checked. `None` if several things differ.
pub fn check_row(ui: &mut Ui, name: &str, is_checked: impl Into<Option<bool>>) -> bool {
    let space = vec2(ui.available_width(), size::FIELD);
    let (row, response) = ui.allocate_exact_size(space, Sense::click());
    let area = Rect::from_min_size(row.min, Vec2::splat(size::CHECK_BOX));
    let area = area.translate(vec2(0.0, (row.height() - area.height()) / 2.0));
    draw(ui, area, &response, name, is_checked.into());
    response.clicked()
}

/// A box with its name beside it. Returns whether it was clicked. The caller changes the value.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What the box is for.
/// * `is_checked` - Whether it is checked. `None` if several things differ.
pub fn check_line(ui: &mut Ui, name: &str, is_checked: impl Into<Option<bool>>) -> bool {
    let space = vec2(ui.available_width(), size::FIELD);
    let (row, response) = ui.allocate_exact_size(space, Sense::click());
    let middle = row.left_center() + vec2(size::GAP + size::CHECK_BOX / 2.0, 0.0);
    let area = Rect::from_center_size(middle, Vec2::splat(size::CHECK_BOX));
    draw(ui, area, &response, name, is_checked.into());
    let label = row.with_min_x(area.right() + 1.5 * size::GAP);
    let font = FontId::proportional(12.0);
    let ink = Theme::of(ui).text;
    line_text(ui, label, name, font, ink, Align2::LEFT_CENTER);
    response.clicked()
}

/// Draws the box and its mark. The mark is made of lines, since an icon would be too
/// thin at this size.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The box.
/// * `response` - What the user does with it.
/// * `name` - What the box is for.
/// * `is_checked` - Whether it is checked. `None` if several things differ.
fn draw(ui: &Ui, area: Rect, response: &Response, name: &str, is_checked: Option<bool>) {
    let theme = Theme::of(ui);
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::CheckBox, enabled, name);
        info.selected = is_checked;
        info
    });
    let (fill, mark, line) = match (enabled, response.hovered()) {
        (false, _) => (theme.button, theme.disabled, theme.line),
        (true, false) => (theme.green, theme.on_green, theme.outline),
        (true, true) => (theme.green_hover, theme.on_green, theme.text),
    };
    let points: &[Vec2] = match is_checked {
        Some(true) => &[vec2(-3.4, 0.4), vec2(-1.2, 2.6), vec2(3.4, -2.2)],
        Some(false) => &[],
        None => &[vec2(-3.2, 0.0), vec2(3.2, 0.0)],
    };
    if points.is_empty() {
        outline(ui, area, (1.0, line));
    } else {
        pill(ui, area, fill);
        let points = points.iter().map(|offset| area.center() + *offset);
        ui.painter().line(points.collect(), (1.6, mark));
    }
    focus_ring(ui, area, response);
}
