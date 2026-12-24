use crate::menu::{Entry, menu};
use crate::paint::{ink, outline, pill, strong};
use crate::{CHEVRON, Icon, SEVERAL, Theme, size};
use egui::{Popup, Role, Sense, Ui, WidgetInfo, vec2};

/// A list where one name is chosen. Returns the position of another one.
pub fn choice(ui: &mut Ui, name: &str, current: Option<&str>, all: &[&str]) -> Option<usize> {
    let theme = Theme::of(ui);
    let space = vec2(ui.available_width(), size::FIELD);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, enabled, name);
        info.current_text_value = Some(current.unwrap_or(SEVERAL).to_owned());
        info
    });
    let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let fill = match (enabled, response.hovered() || is_open) {
        (false, _) => theme.disabled_fill,
        (true, false) => theme.button,
        (true, true) => theme.hover,
    };
    pill(ui, area, fill);
    if is_open || response.has_focus() {
        outline(ui, area, (1.0, theme.green_text));
    }
    let label = area.with_min_x(area.left() + 13.0);
    let label = label.with_max_x(area.right() - 26.0);
    strong(ui, label, current.unwrap_or(SEVERAL), ink(ui));
    let chevron = area.right_center() - vec2(16.0, 0.0);
    let color = if enabled {
        theme.secondary
    } else {
        theme.disabled
    };
    Icon::ChevronDown.paint(ui, chevron, CHEVRON, color);
    let mut chosen = None;
    menu(&response, |ui| {
        for (index, option) in all.iter().enumerate() {
            let is_current = Some(*option) == current;
            let entry = Entry::new(option).checked(is_current).show(ui);
            if entry.clicked() && !is_current {
                chosen = Some(index);
            }
        }
    });
    chosen
}
