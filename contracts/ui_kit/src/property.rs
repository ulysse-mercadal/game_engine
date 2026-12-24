use crate::check::check_box;
use crate::paint::{line_text, pill, strong};
use crate::{CHEVRON, Icon, SMALL, Theme, fonts, icon_button, size, tr, tr_with};
use egui::collapsing_header::CollapsingState;
use egui::{
    Align, Align2, FontId, Id, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, Vec2,
    WidgetInfo, vec2,
};

/// Left of the labels of a component.
pub(crate) const MARGIN: f32 = 8.0;
/// Between a label and its field.
const LABEL_GAP: f32 = 2.0;
/// Below this width, a field that needs room goes under its label.
const NARROW: f32 = 268.0;

/// A line with the name of a value, and a field to change it.
pub struct Property<'a> {
    label: &'a str,
    is_changed: bool,
    indent: f32,
    needs_room: bool,
}

impl<'a> Property<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            is_changed: false,
            indent: 0.0,
            needs_room: false,
        }
    }

    /// The value is not the one of a new component: an arrow brings it back.
    pub fn changed(mut self, is_changed: bool) -> Self {
        self.is_changed = is_changed;
        self
    }

    /// Distance from the labels that are not in a group. The fields stay aligned.
    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }

    /// For a field with several values.
    pub fn needs_room(mut self) -> Self {
        self.needs_room = true;
        self
    }

    /// `field` draws the control. Also returns whether the arrow was clicked.
    pub fn show<R>(self, ui: &mut Ui, field: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
        let is_stacked = self.needs_room && ui.available_width() < NARROW;
        let width = ui.available_width();
        let (_, row) = ui.allocate_space(vec2(width, size::FIELD));
        let label = row.with_min_x(row.left() + MARGIN + self.indent);
        let field_left = row.left() + MARGIN + (size::LABEL + LABEL_GAP).max(self.indent + 40.0);
        let field_right = row.right() - size::GUTTER;
        let (label, area) = if is_stacked {
            let spacing = std::mem::take(&mut ui.spacing_mut().item_spacing.y);
            let (_, below) = ui.allocate_space(vec2(width, size::FIELD));
            ui.spacing_mut().item_spacing.y = spacing;
            (label.with_max_x(field_right), below)
        } else {
            let area = row.with_min_x(field_left).with_max_x(field_right);
            (label.with_max_x(field_left - LABEL_GAP), area)
        };
        self.draw_label(ui, label);
        let is_reset = self.is_changed && ui.is_enabled() && self.reset_button(ui, gutter(row));
        let layout = Layout::left_to_right(Align::Center);
        let mut inside = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
        (field(&mut inside), is_reset)
    }

    fn draw_label(&self, ui: &Ui, area: Rect) {
        let theme = Theme::of(ui);
        let color = match (ui.is_enabled(), self.is_changed) {
            (false, _) => theme.disabled,
            (true, false) => theme.secondary,
            (true, true) => theme.text,
        };
        let font = FontId::proportional(12.0);
        let shown = line_text(ui, area, self.label, font, color, Align2::LEFT_CENTER);
        if shown.is_cut {
            let id = ui.scope_id().with(("label", self.label));
            let response = ui.interact(area, id, Sense::hover());
            response.on_hover_text(self.label);
        }
    }

    fn reset_button(&self, ui: &mut Ui, area: Rect) -> bool {
        let id = ui.scope_id().with(("reset", self.label));
        let name = tr_with("Reset {name}", &[("name", &self.label)]);
        side_button(ui, id, area, Icon::Reset, &name, tr("Original value"))
    }
}

/// The place of a small button after a line.
pub(crate) fn gutter(line: Rect) -> Rect {
    let center = line.right_center() - vec2(size::GUTTER / 2.0 - 2.0, 0.0);
    Rect::from_center_size(center, Vec2::splat(size::GUTTER))
}

/// A small button beside a field. Returns whether it was clicked.
pub(crate) fn side_button(
    ui: &Ui,
    id: Id,
    area: Rect,
    icon: Icon,
    name: &str,
    tooltip: &str,
) -> bool {
    let theme = Theme::of(ui);
    let enabled = ui.is_enabled();
    let response = ui.interact(area, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    let color = if !enabled {
        theme.disabled
    } else if response.hovered() || response.has_focus() {
        theme.text
    } else {
        theme.secondary
    };
    icon.paint(ui, area.center(), CHEVRON, color);
    response.on_hover_text(tooltip).clicked()
}

/// At the end of the label of numbers that can keep their proportions. `line` comes from
/// [`next_line`](crate::next_line). Returns whether it was clicked.
pub fn link_toggle(ui: &Ui, line: Rect, name: &str, is_on: bool) -> bool {
    let theme = Theme::of(ui);
    let center = line.left_center() + vec2(MARGIN + size::LABEL - size::GUTTER / 2.0, 0.0);
    let area = Rect::from_center_size(center, Vec2::splat(size::GUTTER));
    let id = ui.scope_id().with(("link", name));
    let enabled = ui.is_enabled();
    let response = ui.interact(area, id, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, is_on, name));
    let color = if !enabled {
        theme.disabled
    } else if is_on {
        theme.green_text
    } else if response.hovered() || response.has_focus() {
        theme.text
    } else {
        theme.muted
    };
    Icon::Link.paint(ui, area.center(), CHEVRON, color);
    response.on_hover_text(name).clicked()
}

/// A group of properties that can be folded. `id` is where it is remembered.
pub fn section<R>(
    ui: &mut Ui,
    id: Id,
    label: &str,
    indent: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let theme = Theme::of(ui);
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
    let space = vec2(ui.available_width(), size::ROW);
    let (_, area) = ui.allocate_space(space);
    let response = ui.interact(area, id, Sense::click());
    name_fold(ui, &response, label, state.is_open());
    if response.clicked() {
        state.toggle(ui);
    }
    if response.hovered() {
        pill(ui, area, theme.button);
    }
    if response.has_focus() {
        crate::paint::outline(ui, area, theme.focus());
    }
    let left = area.left() + MARGIN + indent;
    chevron(ui, left + 6.0, area, state.is_open());
    let color = crate::paint::ink(ui);
    strong(ui, area.with_min_x(left + 17.0), label, color);
    let is_open = state.is_open();
    state.store(ui.ctx());
    is_open.then(|| content(ui))
}

/// What the user did with the title of a component.
pub struct Header {
    pub is_open: bool,
    /// The box that turns the component on and off was clicked.
    pub is_toggled: bool,
    /// The button of its menu.
    pub options: Response,
}

/// Title of a component. `enabled` is `None` for those that are always on.
pub fn header(ui: &mut Ui, id: Id, icon: Icon, title: &str, enabled: Option<bool>) -> Header {
    let theme = Theme::of(ui);
    let mut state = CollapsingState::load_with_default_open(ui.ctx(), id, true);
    let space = vec2(ui.available_width(), size::HEADER);
    let (_, area) = ui.allocate_space(space);
    let response = ui.interact(area, id, Sense::click());
    name_fold(ui, &response, title, state.is_open());
    if response.clicked() {
        state.toggle(ui);
    }
    pill(ui, area, theme.header);
    if response.has_focus() {
        crate::paint::outline(ui, area, theme.focus());
    }
    let is_on = enabled != Some(false);
    let ink = if is_on { theme.text } else { theme.disabled };
    chevron(ui, area.left() + 16.0, area, state.is_open());
    let center = area.left_center() + vec2(35.0, 0.0);
    icon.paint(ui, center, SMALL, ink);
    let layout = Layout::right_to_left(Align::Center);
    let right = area.with_max_x(area.right() - 4.0);
    let mut buttons = ui.new_child(UiBuilder::new().max_rect(right).layout(layout));
    let options = icon_button(
        &mut buttons,
        Icon::Options,
        &tr_with("Options of {title}", &[("title", &title)]),
    );
    let mut is_toggled = false;
    if let Some(is_on) = enabled {
        let action = if is_on { tr("Disable") } else { tr("Enable") };
        is_toggled = check_box(&mut buttons, &format!("{action} {title}"), is_on);
    }
    let mut left = area
        .with_min_x(area.left() + 48.0)
        .with_max_x(buttons.min_rect().left() - 6.0);
    if !is_on {
        let font = FontId::proportional(11.0);
        let align = Align2::RIGHT_CENTER;
        let note = line_text(ui, left, tr("Disabled"), font, theme.muted, align);
        left.max.x = note.area.left() - 6.0;
    }
    let font = fonts::bold(12.0);
    let shown = line_text(ui, left, title, font, ink, Align2::LEFT_CENTER);
    if shown.is_cut {
        response.on_hover_text(title);
    }
    let is_open = state.is_open();
    state.store(ui.ctx());
    Header {
        is_open,
        is_toggled,
        options,
    }
}

fn name_fold(ui: &Ui, response: &Response, label: &str, is_open: bool) {
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, is_open, label));
}

fn chevron(ui: &Ui, x: f32, area: Rect, is_open: bool) {
    let icon = match is_open {
        true => Icon::ChevronDown,
        false => Icon::ChevronRight,
    };
    let theme = Theme::of(ui);
    let color = if ui.is_enabled() {
        theme.secondary
    } else {
        theme.disabled
    };
    icon.paint(ui, egui::pos2(x, area.center().y), CHEVRON, color);
}
