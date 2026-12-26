use crate::paint::{line_text, text_width};
use crate::{CHEVRON, Icon, SMALL, Theme, size};
use egui::containers::menu::{MenuConfig, SubMenu, menu_style};
use egui::{
    Align, Align2, FontId, Frame, Id, Layout, Popup, PopupAnchor, PopupCloseBehavior, PopupKind,
    Pos2, Rect, Response, Role, ScrollArea, Sense, SetOpenCommand, Stroke, Ui, UiKind, UiStackInfo,
    Vec2, WidgetInfo, pos2, vec2,
};

/// Opens a menu below a button when it is clicked.
///
/// # Arguments
///
/// * `button` - The button.
/// * `content` - What draws the entries.
pub fn menu(button: &Response, content: impl FnOnce(&mut Ui)) {
    show(Popup::menu(button), content);
}

/// Opens a menu below a button when it is clicked, for things that the user turns on and off. It stays open until
/// they click beside it or press Escape.
///
/// # Arguments
///
/// * `button` - The button.
/// * `content` - What draws the entries.
pub fn menu_that_stays(button: &Response, content: impl FnOnce(&mut Ui)) {
    let behavior = PopupCloseBehavior::CloseOnClickOutside;
    let config = MenuConfig::new().close_behavior(behavior);
    let info = UiStackInfo::new(UiKind::Menu);
    let info = info.with_tag_value(MenuConfig::MENU_CONFIG_TAG, config);
    let popup = Popup::menu(button).gap(4.0).info(info);
    popup
        .close_behavior(behavior)
        .show(|ui| entries(ui, content));
}

/// Opens a menu where the right button of the mouse is clicked.
///
/// # Arguments
///
/// * `target` - What is clicked.
/// * `content` - What draws the entries.
pub fn context_menu(target: &Response, content: impl FnOnce(&mut Ui)) {
    show(Popup::context_menu(target), content);
}

/// Opens a menu under the mouse, for a shortcut. To call at each frame.
///
/// # Arguments
///
/// * `ui` - What the menu is for.
/// * `id` - The id of the menu.
/// * `opens` - Whether to open it now.
/// * `content` - What draws the entries.
pub fn menu_at_pointer(ui: &Ui, id: Id, opens: bool, content: impl FnOnce(&mut Ui)) {
    let anchor = PopupAnchor::PointerFixed;
    let popup = Popup::new(id, ui.ctx().clone(), anchor, ui.layer_id());
    let popup = popup.kind(PopupKind::Menu).style(menu_style);
    let layout = Layout::top_down_justified(Align::Min);
    let opening = opens.then_some(SetOpenCommand::Bool(true));
    show(popup.layout(layout).open_memory(opening), content);
}

/// Opens a menu at a point of the window, for one that a key opens. Returns whether it is still
/// open. The caller calls this at each frame until then.
///
/// # Arguments
///
/// * `ui` - What the menu is for.
/// * `id` - The id of the menu.
/// * `position` - The point.
/// * `content` - What draws the entries.
pub fn menu_at(ui: &Ui, id: Id, position: Pos2, content: impl FnOnce(&mut Ui)) -> bool {
    let mut is_open = true;
    let popup = Popup::new(id, ui.ctx().clone(), position, ui.layer_id());
    show(popup.kind(PopupKind::Menu).open_bool(&mut is_open), content);
    is_open
}

/// Opens a small window below a button when it is clicked. It stays open until the user clicks beside it,
/// presses Escape, or until the content calls [`Ui::close`].
///
/// # Arguments
///
/// * `button` - The button.
/// * `content` - What is in the window.
pub fn window_below(button: &Response, content: impl FnOnce(&mut Ui)) {
    show_window(Popup::menu(button), content);
}

/// Opens the same window as [`window_below`] under the mouse, for a shortcut. To call at each frame.
///
/// # Arguments
///
/// * `ui` - What the window is for.
/// * `id` - The id of the window.
/// * `opens` - Whether to open it now.
/// * `content` - What is in the window.
pub fn window_at_pointer(ui: &Ui, id: Id, opens: bool, content: impl FnOnce(&mut Ui)) {
    let anchor = PopupAnchor::PointerFixed;
    let popup = Popup::new(id, ui.ctx().clone(), anchor, ui.layer_id());
    let opening = opens.then_some(SetOpenCommand::Bool(true));
    show_window(popup.open_memory(opening), content);
}

/// Shows a window that a click inside leaves open, even on a list that opens over it.
///
/// Only one popup is open at a time, so the window gives its place to the list, and takes it back once the
/// list is closed. If the user opens something else instead, the window closes.
///
/// # Arguments
///
/// * `popup` - Where it goes.
/// * `content` - What is in it.
fn show_window(popup: Popup, content: impl FnOnce(&mut Ui)) {
    let (ctx, id) = (popup.ctx().clone(), popup.get_id());
    let is_other_open = || Popup::is_any_open(&ctx) && !Popup::is_id_open(&ctx, id);
    let known = ctx.data(|data| data.get_temp::<UnderList>(id));
    let known = known.unwrap_or_default();
    let is_under = known.is_under && !known.is_left && is_other_open();
    let popup = popup.gap(4.0).layout(Layout::top_down(Align::Min));
    let popup = match is_under {
        true => popup
            .open(true)
            .close_behavior(PopupCloseBehavior::IgnoreClicks),
        false => popup.close_behavior(PopupCloseBehavior::CloseOnClickOutside),
    };
    let shown = popup.show(|ui| Frame::new().inner_margin(6).show(ui, content));
    let shown = shown.map(|shown| shown.response);
    let stays = shown
        .as_ref()
        .is_some_and(|it| is_under || !it.should_close());
    if is_under && !Popup::is_any_open(&ctx) {
        Popup::open_id(&ctx, id);
    }
    let new = UnderList {
        is_under: stays && is_other_open(),
        is_left: is_under && shown.is_some_and(|it| it.clicked_elsewhere()),
    };
    ctx.data_mut(|data| data.insert_temp(id, new));
}

/// How a window is under a list that it opened.
#[derive(Clone, Copy, Default)]
struct UnderList {
    is_under: bool,
    /// The user clicked beside the window. If something is still open after that, it is not the list anymore.
    is_left: bool,
}

/// Left above and below a menu that is as high as the window.
const MARGIN: f32 = 24.0;

/// Shows the entries of a menu, which scroll if there are too many for the window.
///
/// # Arguments
///
/// * `popup` - Where the menu goes.
/// * `content` - What draws the entries.
fn show(popup: Popup, content: impl FnOnce(&mut Ui)) {
    let popup = popup.gap(4.0);
    popup
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            entries(ui, content);
        });
}

/// Draws the entries of a menu, one just below the other.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `content` - What draws the entries.
fn entries(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let height = ui.ctx().content_rect().height() - 2.0 * MARGIN;
    let entries = ScrollArea::vertical().min_scrolled_height(height);
    entries.max_height(height).show(ui, content);
}

/// A line of a menu.
pub struct Entry<'a> {
    label: &'a str,
    icon: Option<Icon>,
    is_checked: bool,
    /// Whether it is on, for one that the user turns on and off.
    is_on: Option<bool>,
    help: &'a str,
    value: &'a str,
    opens_menu: bool,
    shortcut: String,
    is_enabled: bool,
}

/// Left of the label, for an icon or a check mark.
const ICON_SPACE: f32 = 33.0;
const PADDING: f32 = 12.0;

impl<'a> Entry<'a> {
    /// An entry that can be used.
    ///
    /// # Arguments
    ///
    /// * `label` - What is written on it.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            is_checked: false,
            is_on: None,
            help: "",
            value: "",
            opens_menu: false,
            shortcut: String::new(),
            is_enabled: true,
        }
    }

    /// Adds an icon before the label.
    ///
    /// # Arguments
    ///
    /// * `icon` - The icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shows a mark on what is chosen.
    ///
    /// # Arguments
    ///
    /// * `is_checked` - Whether it is chosen.
    pub fn checked(mut self, is_checked: bool) -> Self {
        self.is_checked = is_checked;
        self
    }

    /// Shows a round box, for something that is on or off whatever the other entries are.
    ///
    /// # Arguments
    ///
    /// * `is_on` - Whether it is on.
    pub fn toggle(mut self, is_on: bool) -> Self {
        self.is_on = Some(is_on);
        self
    }

    /// Writes what the entry is for, below the label.
    ///
    /// # Arguments
    ///
    /// * `help` - A few words.
    pub fn help(mut self, help: &'a str) -> Self {
        self.help = help;
        self
    }

    /// Writes what is chosen in the menu that the entry opens.
    ///
    /// # Arguments
    ///
    /// * `value` - The choice.
    pub fn value(mut self, value: &'a str) -> Self {
        self.value = value;
        self
    }

    /// Writes the keys that do the same.
    ///
    /// # Arguments
    ///
    /// * `shortcut` - The names of the keys.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = shortcut.into();
        self
    }

    /// Whether the entry can be used now. It is still shown if it cannot.
    ///
    /// # Arguments
    ///
    /// * `is_enabled` - Whether it can be used.
    pub fn enabled(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }

    /// Draws the entry.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    pub fn show(self, ui: &mut Ui) -> Response {
        ui.add_enabled_ui(self.is_enabled, |ui| self.draw(ui)).inner
    }

    /// Draws the entry, with other entries beside it while the mouse is over it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw. It is in a menu.
    /// * `content` - What draws the other entries.
    pub fn show_menu(mut self, ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
        let ink = Theme::of(ui).muted;
        self.opens_menu = true;
        let response = self.show(ui);
        let end = pos2(response.rect.right() - PADDING, response.rect.center().y);
        Icon::ChevronRight.paint(ui, end, SMALL, ink);
        SubMenu::new().show(ui, &response, |ui| entries(ui, content));
    }

    /// Draws the entry, with the state that is set around it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    fn draw(&self, ui: &mut Ui) -> Response {
        let (area, response) = ui.allocate_exact_size(self.space(ui), Sense::click());
        response.widget_info(|| self.info());
        let theme = Theme::of(ui);
        if self.is_enabled && (response.hovered() || response.has_focus()) {
            let radius = size::MENU_ENTRY / 2.0;
            ui.painter().rect_filled(area, radius, theme.hover);
        }
        let (ink, faint) = match self.is_enabled {
            true => (theme.text, theme.muted),
            false => (theme.disabled, theme.disabled),
        };
        self.mark(ui, pos2(area.left() + 17.0, area.center().y));
        let label = area.with_min_x(area.left() + ICON_SPACE);
        let (font, small) = (FontId::proportional(12.0), FontId::proportional(11.0));
        let align = Align2::LEFT_CENTER;
        if self.help.is_empty() {
            line_text(ui, label, self.label, font, ink, align);
        } else {
            let (label, help) = label
                .shrink2(vec2(0.0, 4.0))
                .split_top_bottom_at_fraction(0.5);
            line_text(ui, label, self.label, font, ink, align);
            line_text(ui, help, self.help, small, faint, align);
        }
        let (right, font) = self.right();
        let place = area.with_max_x(area.right() - self.right_margin());
        line_text(ui, place, right, font, faint, Align2::RIGHT_CENTER);
        response
    }

    /// The room that the entry takes.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    fn space(&self, ui: &Ui) -> Vec2 {
        let label = text_width(ui, self.label, FontId::proportional(12.0));
        let help = text_width(ui, self.help, FontId::proportional(11.0));
        let (right, font) = self.right();
        let right = match right.is_empty() {
            true => self.right_margin(),
            false => 24.0 + text_width(ui, right, font) + self.right_margin(),
        };
        let content = ICON_SPACE + label.max(help) + right;
        let width = match ui.is_sizing_pass() {
            true => content.max(140.0),
            false => ui.available_width().max(content),
        };
        let help = if self.help.is_empty() { 0.0 } else { 12.0 };
        vec2(width, size::MENU_ENTRY + help)
    }

    /// What is written on the right, and how.
    fn right(&self) -> (&str, FontId) {
        match self.value.is_empty() {
            true => (&self.shortcut, FontId::monospace(11.0)),
            false => (self.value, FontId::proportional(12.0)),
        }
    }

    /// The room on the right of what is written there, with the arrow of the menu that opens.
    fn right_margin(&self) -> f32 {
        match self.opens_menu {
            true => PADDING + 14.0,
            false => PADDING,
        }
    }

    /// What screen readers say.
    fn info(&self) -> WidgetInfo {
        let role = match self.is_on {
            Some(_) => Role::CheckBox,
            None => Role::Button,
        };
        let mut info = WidgetInfo::labeled(role, self.is_enabled, self.label);
        info.selected = self.is_on.or(self.is_checked.then_some(true));
        info
    }

    /// Draws what is on the left: whether the entry is chosen or on, or else its icon.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `center` - The middle.
    fn mark(&self, ui: &Ui, center: Pos2) {
        const RADIUS: f32 = 7.0;
        let theme = Theme::of(ui);
        match (self.is_on, self.icon) {
            (Some(true), _) => {
                ui.painter().circle_filled(center, RADIUS, theme.green);
                Icon::Check.paint(ui, center, CHEVRON, theme.on_green);
            }
            (Some(false), _) => {
                let line = Stroke::new(1.0, theme.outline);
                ui.painter().circle_stroke(center, RADIUS - 0.5, line);
            }
            (None, _) if self.is_checked => {
                Icon::Check.paint(ui, center, SMALL, theme.green_text);
            }
            (None, Some(icon)) => {
                let ink = match self.is_enabled {
                    true => theme.text,
                    false => theme.disabled,
                };
                icon.paint(ui, center, SMALL, ink);
            }
            (None, None) => {}
        }
    }

    /// Writes what a menu is for, or the title of a group of entries.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `text` - A few words.
    pub fn title(ui: &mut Ui, text: &str) {
        let font = FontId::proportional(11.0);
        let content = text_width(ui, text, font.clone()) + 2.0 * PADDING;
        let width = match ui.is_sizing_pass() {
            true => content,
            false => ui.available_width().max(content),
        };
        let (area, response) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
        let area = area.shrink2(vec2(PADDING, 0.0));
        let ink = Theme::of(ui).muted;
        line_text(ui, area, text, font, ink, Align2::LEFT_CENTER);
    }

    /// Draws a line between two groups of entries.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    pub fn separator(ui: &mut Ui) {
        let width = match ui.is_sizing_pass() {
            true => 0.0,
            false => ui.available_width(),
        };
        let (area, _) = ui.allocate_exact_size(vec2(width, 9.0), Sense::hover());
        let line = Rect::from_center_size(area.center(), vec2(area.width() - 20.0, 1.0));
        ui.painter().rect_filled(line, 0.0, Theme::of(ui).line);
    }
}
