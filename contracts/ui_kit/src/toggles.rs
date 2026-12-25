use crate::paint::{outline, pill, strong};
use crate::{Theme, size};
use egui::{Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};

const LETTERS: [&str; 3] = ["X", "Y", "Z"];

/// What can be turned on for each axis, in a single field. Returns the axis that was clicked: the
/// caller changes the value.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `name` - What the user reads before the field.
/// * `is_on` - For each axis. `None` for one that is not the same everywhere, which has a dash.
pub fn axis_toggles(ui: &mut Ui, name: &str, is_on: [Option<bool>; 3]) -> Option<usize> {
    let theme = Theme::of(ui);
    let enabled = ui.is_enabled();
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), size::FIELD));
    let fill = match enabled {
        true => theme.field,
        false => theme.disabled_fill,
    };
    pill(ui, area, fill);
    let width = area.width() / LETTERS.len() as f32;
    let mut clicked = None;
    for (index, (letter, is_on)) in LETTERS.into_iter().zip(is_on).enumerate() {
        let left = area.left() + width * index as f32;
        let part = Rect::from_min_size(pos2(left, area.top()), vec2(width, area.height()));
        let id = ui.scope_id().with(("axis", name, index));
        let response = ui.interact(part, id, Sense::click());
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::CheckBox, enabled, format!("{name} {letter}"));
            info.selected = is_on;
            info
        });
        if is_on == Some(true) {
            pill(ui, part, theme.gauge);
        } else if response.hovered() {
            pill(ui, part, theme.field_hover);
        }
        if response.has_focus() {
            outline(ui, part, theme.focus());
        }
        let color = match (enabled, is_on != Some(false) || response.hovered()) {
            (false, _) => theme.disabled,
            (true, true) => theme.axes[index],
            (true, false) => theme.muted,
        };
        let text = part.with_min_x(part.center().x - 4.0);
        strong(ui, text, letter, color);
        if is_on.is_none() {
            let dash = Rect::from_center_size(part.center() + vec2(0.0, 8.0), vec2(8.0, 1.5));
            ui.painter().rect_filled(dash, 0.0, color);
        }
        if response.clicked() {
            clicked = Some(index);
        }
    }
    clicked
}
