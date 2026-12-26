use crate::menu::{Entry, menu};
use crate::paint::{ink, line_text, outline, pill, strong, text_width};
use crate::tr;
use crate::{CHEVRON, Icon, SEVERAL, SMALL, Theme, semibold, size};
use egui::{
    Align2, FontId, Popup, Rect, Response, Role, ScrollArea, Sense, Ui, Vec2, WidgetInfo, vec2,
};

/// A longer list scrolls.
const HIGHEST: f32 = 400.0;
/// The height of a closed list in a toolbar.
const TOOL_HEIGHT: f32 = 28.0;
/// The width of a group of names.
const COLUMN: f32 = 150.0;

/// A list where one name is chosen. Returns the position of another one.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What is chosen.
/// * `current` - The name that is chosen now. `None` if several things differ.
/// * `all` - The names to choose from.
pub fn choice(ui: &mut Ui, name: &str, current: Option<&str>, all: &[&str]) -> Option<usize> {
    let space = vec2(ui.available_width(), size::FIELD);
    show(ui, space, None, name, current, all)
}

/// A list where one name is chosen, as wide as its text. For what is in a line with
/// other things. Returns the position of another one.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What is chosen.
/// * `current` - The name that is chosen now.
/// * `all` - The names to choose from.
pub fn small_choice(ui: &mut Ui, name: &str, current: &str, all: &[&str]) -> Option<usize> {
    let space = vec2(text_width(ui, current, semibold(12.0)) + 40.0, size::ROW);
    show(ui, space, None, name, Some(current), all)
}

/// A list where one name is chosen, with an icon and as wide as its text. For a
/// toolbar. Returns the position of another one.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `icon` - The icon before the text.
/// * `name` - What is chosen.
/// * `current` - The name that is chosen now.
/// * `all` - The names to choose from.
pub fn tool_choice(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    current: &str,
    all: &[&str],
) -> Option<usize> {
    let space = vec2(tool_width(ui, current), TOOL_HEIGHT);
    show(ui, space, Some(icon), name, Some(current), all)
}

/// Names of [`grouped_choice`] that go together.
pub struct ChoiceGroup<'a> {
    /// Written above them.
    pub title: &'a str,
    /// The names to choose from, each with its icon.
    pub names: Vec<(Icon, &'a str)>,
}

/// A list where one name is chosen, as [`tool_choice`] is, with the names in a column for each
/// group. Returns the positions of the group and of the name in it, if the user chose another
/// one.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `name` - What is chosen.
/// * `current` - The positions of the group and of the name that is chosen now.
/// * `groups` - The names to choose from.
pub fn grouped_choice(
    ui: &mut Ui,
    name: &str,
    current: [usize; 2],
    groups: &[ChoiceGroup],
) -> Option<[usize; 2]> {
    let (icon, text) = groups[current[0]].names[current[1]];
    let space = vec2(tool_width(ui, text), TOOL_HEIGHT);
    let response = button(ui, space, Some(icon), name, Some(text));
    let mut chosen = None;
    menu(&response, |ui| {
        ui.horizontal_top(|ui| {
            for (index, group) in groups.iter().enumerate() {
                let checked = (index == current[0]).then_some(current[1]);
                let entry = ui.vertical(|ui| column(ui, group, checked)).inner;
                chosen = chosen.or(entry.map(|entry| [index, entry]));
            }
        });
    });
    chosen.filter(|chosen| *chosen != current)
}

/// Draws the names of a group, below its title. Returns the position of the one that is clicked.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `group` - The group.
/// * `checked` - The position of the name that is chosen now, if it is in this group.
fn column(ui: &mut Ui, group: &ChoiceGroup, checked: Option<usize>) -> Option<usize> {
    ui.set_width(COLUMN);
    let (area, _) = ui.allocate_exact_size(vec2(COLUMN, size::MENU_ENTRY), Sense::hover());
    let area = area.with_min_x(area.left() + 12.0);
    let (font, ink) = (FontId::proportional(11.0), Theme::of(ui).muted);
    line_text(ui, area, group.title, font, ink, Align2::LEFT_CENTER);
    let mut chosen = None;
    for (index, (icon, name)) in group.names.iter().enumerate() {
        let is_checked = checked == Some(index);
        let entry = Entry::new(name).icon(*icon).checked(is_checked);
        if entry.show(ui).clicked() {
            chosen = Some(index);
        }
    }
    chosen
}

/// The width of a list in a toolbar.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `current` - The name that is chosen now.
fn tool_width(ui: &Ui, current: &str) -> f32 {
    text_width(ui, current, semibold(12.0)) + 63.0
}

/// Draws the list, and opens it when it is clicked. Returns the position of another
/// name that the user chose.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `space` - The size of the closed list.
/// * `icon` - The icon before the text, if any.
/// * `name` - What is chosen.
/// * `current` - The name that is chosen now. `None` if several things differ.
/// * `all` - The names to choose from.
fn show(
    ui: &mut Ui,
    space: Vec2,
    icon: Option<Icon>,
    name: &str,
    current: Option<&str>,
    all: &[&str],
) -> Option<usize> {
    let response = button(ui, space, icon, name, current);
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

/// Draws the button that opens the list.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `space` - The size of the button.
/// * `icon` - The icon before the text, if any.
/// * `name` - What is chosen.
/// * `current` - The name that is chosen now. `None` if several things differ.
fn button(
    ui: &mut Ui,
    space: Vec2,
    icon: Option<Icon>,
    name: &str,
    current: Option<&str>,
) -> Response {
    let (area, response) = ui.allocate_exact_size(space, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| {
        let mut info = WidgetInfo::labeled(Role::ComboBox, enabled, name);
        info.current_text_value = Some(current.unwrap_or(tr(SEVERAL)).to_owned());
        info
    });
    closed(ui, area, &response, icon, current);
    response
}

/// Draws the list as it is while it is closed: the name that is chosen, and a chevron.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - The list.
/// * `response` - What the user does on it.
/// * `icon` - The icon before the text, if any.
/// * `current` - The name that is chosen now. `None` if several things differ.
fn closed(ui: &Ui, area: Rect, response: &Response, icon: Option<Icon>, current: Option<&str>) {
    let theme = Theme::of(ui);
    let enabled = ui.is_enabled();
    let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(response));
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
}
