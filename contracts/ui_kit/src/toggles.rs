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
/// * `is_on` - For each axis.
pub fn axis_toggles(ui: &mut Ui, name: &str, is_on: [bool; 3]) -> Option<usize> {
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
            WidgetInfo::selected(Role::CheckBox, enabled, is_on, format!("{name} {letter}"))
        });
        if is_on {
            pill(ui, part, theme.gauge);
        } else if response.hovered() {
            pill(ui, part, theme.field_hover);
        }
        if response.has_focus() {
            outline(ui, part, theme.focus());
        }
        let color = match (enabled, is_on || response.hovered()) {
            (false, _) => theme.disabled,
            (true, true) => theme.axes[index],
            (true, false) => theme.muted,
        };
        let text = part.with_min_x(part.center().x - 4.0);
        strong(ui, text, letter, color);
        if response.clicked() {
            clicked = Some(index);
        }
    }
    clicked
}
