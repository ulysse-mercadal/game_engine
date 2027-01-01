use super::{Changes, Contents, Stack, drag, inside, square};
use editor_api::egui::{Color32, Id, Popup, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use editor_api::ui_kit::{
    Entry, Icon, SMALL, Theme, badge, line_text, line_top, menu, semibold, size, tr_with,
};

/// What the tab of a panel shows.
#[derive(Clone, Debug)]
pub struct Tab {
    pub title: String,
    pub icon: Icon,
    /// Numbers after the title, if they are not 0.
    pub errors: usize,
    pub warnings: usize,
    pub has_failed: bool,
    /// See `Panel::can_be_narrow`.
    pub can_be_narrow: bool,
}

/// Around the tabs, and around the text of each one.
const MARGIN: f32 = 6.0;
const PADDING: f32 = 9.0;
const TITLE: f32 = PADDING + SMALL + 5.0;
/// For the button of the menu, and the one of the hidden tabs.
const BUTTON_SPACE: f32 = 32.0;
const MORE_SPACE: f32 = 34.0;

/// Draws a stack: its tabs, and the panel that is in front.
///
/// The panel keeps its state when it moves to another stack.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `area` - Where the stack is.
/// * `id` - What tells the stack from the others.
/// * `stack` - The stack.
/// * `contents` - What draws the panels and tells their titles.
/// * `changes` - What the user does with the panels.
pub(super) fn ui(
    ui: &mut Ui,
    area: Rect,
    id: Id,
    stack: &mut Stack,
    contents: &mut Contents,
    changes: &mut Changes,
) {
    let theme = Theme::of(ui);
    let radius = f32::from(size::PANEL_RADIUS);
    ui.painter().rect_filled(area, radius, theme.panel);
    let bar = area.with_max_y(area.top() + size::TAB_BAR);
    show_bar(
        &mut inside(ui, id.with("tabs"), bar),
        bar,
        stack,
        contents,
        changes,
    );
    let content = area.with_min_y(bar.bottom());
    if let Some(panel) = stack.panels.get(stack.active) {
        let id = Id::unique(("panel", panel));
        (contents.draw)(panel, &mut inside(ui, id, content));
    }
    if let Some(target) = drag::targets(ui, area, bar, stack) {
        changes.target = Some((stack.panels[0].clone(), target));
    }
}

/// Draws a panel in a narrow column, without its tab.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `area` - Where the column is.
/// * `panel` - The id of the panel.
/// * `contents` - What draws the panels.
pub(super) fn narrow(ui: &mut Ui, area: Rect, panel: &str, contents: &mut Contents) {
    let radius = f32::from(size::PANEL_RADIUS);
    ui.painter().rect_filled(area, radius, Theme::of(ui).panel);
    let id = Id::unique(("panel", panel));
    let content = area.with_min_y(area.top() + MARGIN);
    (contents.draw)(panel, &mut inside(ui, id, content));
}

/// Draws the tabs of a stack. Those that do not fit are in a menu. The menu of the panel leaves its
/// place to the last tab if this is all that it needs: a tab can be closed without the menu.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `bar` - Where the tabs go.
/// * `stack` - The stack.
/// * `contents` - What draws the panels and tells their titles.
/// * `changes` - What the user does with the panels.
fn show_bar(ui: &mut Ui, bar: Rect, stack: &mut Stack, contents: &Contents, changes: &mut Changes) {
    let tabs: Vec<_> = stack
        .panels
        .iter()
        .map(|panel| tab(panel, contents))
        .collect();
    let widths: Vec<_> = tabs.iter().map(|tab| width(ui, tab)).collect();
    let whole = bar.width() - 2.0 * MARGIN;
    let is_tight = total(&widths) > bar.width() - MARGIN - BUTTON_SPACE && total(&widths) <= whole;
    let room = match is_tight {
        true => whole,
        false => bar.width() - MARGIN - BUTTON_SPACE,
    };
    let visible = visible(&widths, stack.active, room);
    let mut left = bar.left() + MARGIN;
    let mut activated = None;
    for index in &visible {
        let (panel, tab) = (&stack.panels[*index], &tabs[*index]);
        let width = widths[*index].min(room);
        let place = pos2(left, bar.center().y - size::ROW / 2.0);
        let area = Rect::from_min_size(place, vec2(width, size::ROW));
        if show_tab(ui, area, panel, tab, *index == stack.active, changes) {
            activated = Some(*index);
        }
        left = area.right() + 2.0;
    }
    if visible.len() < tabs.len() {
        let area = Rect::from_min_size(pos2(left, bar.top()), vec2(MORE_SPACE, bar.height()));
        let hidden = (0..tabs.len()).filter(|index| !visible.contains(index));
        let hidden: Vec<_> = hidden.map(|index| (index, &tabs[index])).collect();
        activated = activated.or(show_more(ui, area, &hidden));
    }
    if !is_tight {
        options(ui, bar, stack, &tabs, changes);
    }
    stack.active = activated.unwrap_or(stack.active);
}

/// What the tab of a panel shows. A panel that is not there anymore only has its id.
///
/// # Arguments
///
/// * `panel` - The id of the panel.
/// * `contents` - What draws the panels and tells their titles.
fn tab(panel: &str, contents: &Contents) -> Tab {
    (contents.tab)(panel).unwrap_or_else(|| Tab {
        title: panel.to_owned(),
        icon: Icon::Plugin,
        errors: 0,
        warnings: 0,
        has_failed: false,
        can_be_narrow: false,
    })
}

/// The width that all the tabs need, with what is between them.
///
/// # Arguments
///
/// * `widths` - The width of each tab.
fn total(widths: &[f32]) -> f32 {
    let gaps = 2.0 * widths.len().saturating_sub(1) as f32;
    widths.iter().sum::<f32>() + gaps
}

/// Which tabs fit. The active one always does.
///
/// # Arguments
///
/// * `widths` - The width of each tab.
/// * `active` - The position of the active one.
/// * `room` - The width that they have together.
fn visible(widths: &[f32], active: usize, room: f32) -> Vec<usize> {
    if total(widths) <= room {
        return (0..widths.len()).collect();
    }
    let mut left = room - MORE_SPACE - widths.get(active).copied().unwrap_or_default();
    let mut visible = Vec::new();
    for (index, width) in widths.iter().enumerate() {
        if index == active {
            visible.push(index);
        } else if left >= width + 2.0 {
            left -= width + 2.0;
            visible.push(index);
        }
    }
    visible
}

/// The width of a title.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `text` - The title.
fn title_width(ui: &Ui, text: &str) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), semibold(12.0), Color32::WHITE);
    galley.size().x
}

/// Texts of the badges of a tab, with whether they are about errors.
///
/// # Arguments
///
/// * `tab` - What the tab shows.
fn badges(tab: &Tab) -> impl Iterator<Item = (String, bool)> {
    let failed = tab.has_failed.then(|| ("!".to_owned(), true));
    let errors = (tab.errors > 0).then(|| (tab.errors.to_string(), true));
    let warnings = (tab.warnings > 0).then(|| (tab.warnings.to_string(), false));
    failed.into_iter().chain(errors).chain(warnings)
}

/// The width that a tab needs.
///
/// # Arguments
///
/// * `ui` - Any part of the window.
/// * `tab` - What the tab shows.
fn width(ui: &Ui, tab: &Tab) -> f32 {
    let badges = badges(tab).map(|(text, _)| 5.0 + (title_width(ui, &text) + 12.0).max(18.0));
    let title = TITLE + title_width(ui, &tab.title);
    (title + badges.sum::<f32>() + PADDING).ceil()
}

/// Draws a tab, that the user can click, drag or close. Returns whether it was clicked.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `area` - Where the tab is.
/// * `panel` - The id of its panel.
/// * `tab` - What the tab shows.
/// * `is_active` - Whether its panel is in front.
/// * `changes` - What the user does with the panels.
fn show_tab(
    ui: &mut Ui,
    area: Rect,
    panel: &str,
    tab: &Tab,
    is_active: bool,
    changes: &mut Changes,
) -> bool {
    let theme = Theme::of(ui);
    let id = Id::unique(("tab", panel));
    let response = ui.interact(area, id, Sense::click_and_drag());
    let title = &*tab.title;
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, is_active, title));
    drag::follow(ui, &response, panel, tab, changes);
    let is_hovered = ui.rect_contains_pointer(area);
    let fill = match (is_active, is_hovered) {
        (true, _) => theme.button,
        (false, true) => theme.thin_line,
        (false, false) => Color32::TRANSPARENT,
    };
    let ink = if is_active || is_hovered {
        theme.text
    } else {
        theme.secondary
    };
    let faded = if response.dragged() { 0.5 } else { 1.0 };
    let radius = area.height() / 2.0;
    ui.painter()
        .rect_filled(area, radius, fill.gamma_multiply(faded));
    if response.has_focus() {
        let kind = editor_api::egui::StrokeKind::Inside;
        ui.painter().rect_stroke(area, radius, theme.focus(), kind);
    }
    draw(ui, area, tab, ink.gamma_multiply(faded));
    if is_hovered && !response.dragged() && close(ui, area, id, title, fill) {
        changes.closed = Some(panel.to_owned());
        return false;
    }
    response.clicked()
}

/// Draws the icon, the title and the badges of a tab.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `area` - Where the tab is.
/// * `tab` - What the tab shows.
/// * `ink` - The color of its text.
pub fn draw(ui: &Ui, area: Rect, tab: &Tab, ink: Color32) {
    let theme = Theme::of(ui);
    let middle = area.center().y;
    let icon = pos2(area.left() + PADDING + SMALL / 2.0, middle);
    tab.icon.paint(ui, icon, SMALL, ink);
    let title = area.with_min_x(area.left() + TITLE);
    let galley = ui
        .painter()
        .layout_no_wrap(tab.title.clone(), semibold(12.0), ink);
    let place = pos2(title.left(), line_top(ui, &galley, middle));
    let mut end = place.x + galley.size().x;
    ui.painter().galley(place, galley, ink);
    for (text, is_error) in badges(tab) {
        let (color, fill) = match is_error {
            true => (theme.error, theme.error_fill),
            false => (theme.warning, theme.warning_fill),
        };
        end = badge(ui, pos2(end + 5.0, middle), &text, color, fill).right();
    }
}

/// Draws a cross over the end of a tab, which does not get wider for it. Returns whether it
/// was clicked.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `area` - Where the tab is.
/// * `id` - What tells the tab from the others.
/// * `title` - The title of its panel.
/// * `fill` - The color behind it.
fn close(ui: &Ui, area: Rect, id: Id, title: &str, fill: Color32) -> bool {
    let theme = Theme::of(ui);
    let place = square(area.right_center() - vec2(12.0, 0.0), 18.0);
    let response = ui.interact(place, id.with("close"), Sense::click());
    let name = tr_with("Close {title}", &[("title", &title)]);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    ui.painter().circle_filled(place.center(), 11.0, fill);
    let ink = match response.hovered() {
        true => theme.text,
        false => theme.secondary,
    };
    Icon::Close.paint(ui, place.center(), 12.0, ink);
    response.clicked()
}

/// A menu with the tabs that do not fit. Returns the one that was chosen.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `area` - Where its button is.
/// * `hidden` - The tabs that do not fit, with their positions.
fn show_more(ui: &mut Ui, area: Rect, hidden: &[(usize, &Tab)]) -> Option<usize> {
    let theme = Theme::of(ui);
    let id = ui.scope_id().with("more");
    let place = Rect::from_center_size(area.center(), vec2(area.width() - 4.0, size::ROW));
    let response = ui.interact(place, id, Sense::click());
    let text = format!("+{}", hidden.len());
    let name = tr_with("{count} other tabs", &[("count", &hidden.len())]);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    let is_lit = response.hovered() || Popup::is_id_open(ui.ctx(), id);
    if is_lit {
        ui.painter()
            .rect_filled(place, size::ROW / 2.0, theme.button);
    }
    let ink = if is_lit { theme.text } else { theme.secondary };
    let align = editor_api::egui::Align2::CENTER_CENTER;
    line_text(ui, place, &text, semibold(12.0), ink, align);
    let mut chosen = None;
    menu(&response, |ui| {
        for (index, tab) in hidden {
            if Entry::new(&tab.title).icon(tab.icon).show(ui).clicked() {
                chosen = Some(*index);
            }
        }
    });
    chosen
}

/// The menu of the panel that is in front, at the end of the bar.
///
/// # Arguments
///
/// * `ui` - The window.
/// * `bar` - Where the tabs are.
/// * `stack` - The stack.
/// * `tabs` - What each tab shows.
/// * `changes` - What the user does with the panels.
fn options(ui: &mut Ui, bar: Rect, stack: &Stack, tabs: &[Tab], changes: &mut Changes) {
    let (Some(panel), Some(tab)) = (stack.panels.get(stack.active), tabs.get(stack.active)) else {
        return;
    };
    let place = square(bar.right_center() - vec2(18.0, 0.0), size::ROW);
    let mut inside = inside(ui, ui.scope_id().with("options"), place);
    let name = tr_with("Options of the panel {title}", &[("title", &tab.title)]);
    let button = editor_api::ui_kit::icon_button(&mut inside, Icon::Options, &name);
    menu(&button, |ui| {
        let label = tr_with("Close {title}", &[("title", &tab.title)]);
        if Entry::new(&label).icon(Icon::Close).show(ui).clicked() {
            changes.closed = Some(panel.clone());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::visible;

    #[test]
    fn the_active_tab_is_shown_even_without_room() {
        let widths = [80.0, 80.0, 80.0, 80.0];
        assert_eq!(visible(&widths, 3, 400.0), [0, 1, 2, 3]);
        assert_eq!(visible(&widths, 3, 200.0), [0, 3]);
        assert_eq!(visible(&widths, 2, 50.0), [2]);
    }
}
