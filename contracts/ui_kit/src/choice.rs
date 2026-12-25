use crate::menu::{Entry, menu};
use crate::paint::{ink, outline, pill, strong, text_width};
use crate::tr;
use crate::{CHEVRON, Icon, SEVERAL, SMALL, Theme, semibold, size};
use egui::{Popup, Role, ScrollArea, Sense, Ui, Vec2, WidgetInfo, vec2};

/// A longer list scrolls.
const HIGHEST: f32 = 400.0;

/// A list where one name is chosen. Returns the position of another one.
pub fn choice(ui: &mut Ui, name: &str, current: Option<&str>, all: &[&str]) -> Option<usize> {
    let space = vec2(ui.available_width(), size::FIELD);
    show(ui, space, None, name, current, all)
}

/// The same, as wide as its text. For what is in a line with other things.
pub fn small_choice(ui: &mut Ui, name: &str, current: &str, all: &[&str]) -> Option<usize> {
    let space = vec2(text_width(ui, current, semibold(12.0)) + 40.0, size::ROW);
    show(ui, space, None, name, Some(current), all)
}

/// The same with an icon, as wide as its text. For a toolbar.
pub fn tool_choice(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    current: &str,
    all: &[&str],
) -> Option<usize> {
    let space = vec2(text_width(ui, current, semibold(12.0)) + 63.0, 28.0);
    show(ui, space, Some(icon), name, Some(current), all)
}

fn show(
    ui: &mut Ui,
    space: Vec2,
    icon: Option<Icon>,
    name: &str,
    current: Option<&str>,
    all: &[&str],
) -> Option<usize> {
    let theme = Theme::of(ui);
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, enabled, name);
        info.current_text_value = Some(current.unwrap_or(tr(SEVERAL)).to_owned());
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
    let mut label = area.with_min_x(area.left() + 13.0);
    if let Some(icon) = icon {
        let center = area.left_center() + vec2(20.0, 0.0);
        icon.paint(ui, center, SMALL, ink(ui));
        label = area.with_min_x(area.left() + 33.0);
    }
    let label = label.with_max_x(area.right() - 26.0);
    strong(ui, label, current.unwrap_or(tr(SEVERAL)), ink(ui));
    let chevron = area.right_center() - vec2(16.0, 0.0);
    let color = if enabled {
        theme.secondary
    } else {
        theme.disabled
    };
    Icon::ChevronDown.paint(ui, chevron, CHEVRON, color);
    let mut chosen = None;
    menu(&response, |ui| {
        ScrollArea::vertical().max_height(HIGHEST).show(ui, |ui| {
            for (index, option) in all.iter().enumerate() {
                let is_current = Some(*option) == current;
                let entry = Entry::new(option).checked(is_current).show(ui);
                if entry.clicked() && !is_current {
                    chosen = Some(index);
                }
            }
        });
    });
    chosen
}
