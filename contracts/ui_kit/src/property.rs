use crate::paint::{line_text, text_width};
use crate::{CHEVRON, Icon, Theme, size, tr, tr_with};
use egui::emath::GuiRounding;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Align2, Color32, FontId, Id, Layout, Rect, Response, Role, Sense, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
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
    /// A line of a panel, with a label and a field.
    ///
    /// # Arguments
    ///
    /// * `label` - What the field changes.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            is_changed: false,
            indent: 0.0,
            needs_room: false,
        }
    }

    /// Shows an arrow that brings the value back, and the label in the color of the
    /// text.
    ///
    /// # Arguments
    ///
    /// * `is_changed` - Whether the value is not the one of a new component.
    pub fn changed(mut self, is_changed: bool) -> Self {
        self.is_changed = is_changed;
        self
    }

    /// Moves the label. The fields stay aligned.
    ///
    /// # Arguments
    ///
    /// * `indent` - Distance from the labels that are not in a group.
    pub fn indent(mut self, indent: f32) -> Self {
        self.indent = indent;
        self
    }

    /// For a field with several values.
    pub fn needs_room(mut self) -> Self {
        self.needs_room = true;
        self
    }

    /// Draws the line. Also returns whether the arrow was clicked.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `field` - What draws the control.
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

    /// Writes the label, on two lines if it is long. It is also in a tooltip if there is no room for it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `area` - Where to write.
    fn draw_label(&self, ui: &Ui, area: Rect) {
        let theme = Theme::of(ui);
        let color = match (ui.is_enabled(), self.is_changed) {
            (false, _) => theme.disabled,
            (true, false) => theme.secondary,
            (true, true) => theme.text,
        };
        let font = FontId::proportional(12.0);
        let has_room = text_width(ui, self.label, font.clone()) <= area.width();
        let is_cut = match has_room {
            true => line_text(ui, area, self.label, font, color, Align2::LEFT_CENTER).is_cut,
            false => two_lines(ui, area, self.label, color),
        };
        if is_cut {
            let id = ui.scope_id().with(("label", self.label));
            let response = ui.interact(area, id, Sense::hover());
            response.on_hover_text(self.label);
        }
    }

    /// Draws the arrow. Returns whether it was clicked.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `area` - Where to draw it.
    fn reset_button(&self, ui: &mut Ui, area: Rect) -> bool {
        let id = ui.scope_id().with(("reset", self.label));
        let name = tr_with("Reset {name}", &[("name", &self.label)]);
        side_button(ui, id, area, Icon::Reset, &name, tr("Original value"))
    }
}

/// Writes a text on two lines at most, in the middle of the height of an area. Returns whether its end is cut.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `area` - Where to write.
/// * `text` - The text.
/// * `color` - Its color.
fn two_lines(ui: &Ui, area: Rect, text: &str, color: Color32) -> bool {
    const SIZE: f32 = 11.0;
    const LINE: f32 = 12.0;
    let format = TextFormat {
        line_height: Some(LINE),
        ..TextFormat::simple(FontId::proportional(SIZE), color)
    };
    let mut job = LayoutJob::single_section(text.to_owned(), format);
    job.wrap.max_width = area.width();
    job.wrap.max_rows = 2;
    let galley = ui.painter().layout_job(job);
    let is_cut = galley.elided;
    let top = area.center().y - galley.size().y / 2.0;
    let place = pos2(area.left(), top.round_to_pixels(ui.pixels_per_point()));
    ui.painter().galley(place, galley, color);
    is_cut
}

/// Two controls in the place of one. Returns what both of them do.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `width` - The one of the second control. The first one takes the rest.
/// * `first` - Draws the first control.
/// * `second` - Draws the second one.
pub fn beside<A, B>(
    ui: &mut Ui,
    width: f32,
    first: impl FnOnce(&mut Ui) -> A,
    second: impl FnOnce(&mut Ui) -> B,
) -> (A, B) {
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), size::FIELD));
    let split = area.right() - width;
    let part = |ui: &mut Ui, area| {
        let layout = Layout::left_to_right(Align::Center);
        ui.new_child(UiBuilder::new().max_rect(area).layout(layout))
    };
    let first = first(&mut part(ui, area.with_max_x(split - size::GAP)));
    let second = second(&mut part(ui, area.with_min_x(split)));
    (first, second)
}

/// The place of a small button after a line.
///
/// # Arguments
///
/// * `line` - The line.
pub(crate) fn gutter(line: Rect) -> Rect {
    let center = line.right_center() - vec2(size::GUTTER / 2.0 - 2.0, 0.0);
    Rect::from_center_size(center, Vec2::splat(size::GUTTER))
}

/// A small button beside a field. Returns whether it was clicked.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `id` - The id of the button.
/// * `area` - Where it is.
/// * `icon` - What it shows.
/// * `name` - What it does, for screen readers.
/// * `tooltip` - What it does, for the user.
pub(crate) fn side_button(
    ui: &Ui,
    id: Id,
    area: Rect,
    icon: Icon,
    name: &str,
    tooltip: &str,
) -> bool {
    let response = side_area(ui, id, area, name);
    draw_side_icon(ui, &response, icon);
    response.on_hover_text(tooltip).clicked()
}

/// What the user does with a small button beside a field, that is not drawn yet.
///
/// # Arguments
///
/// * `ui` - Where it is.
/// * `id` - The id of the button.
/// * `area` - Where it is.
/// * `name` - What it does, for screen readers.
pub(crate) fn side_area(ui: &Ui, id: Id, area: Rect, name: &str) -> Response {
    let enabled = ui.is_enabled();
    let response = ui.interact(area, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    response
}

/// Draws the icon of a small button beside a field.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `response` - The button, from [`side_area`].
/// * `icon` - What it shows.
pub(crate) fn draw_side_icon(ui: &Ui, response: &Response, icon: Icon) {
    let theme = Theme::of(ui);
    let color = if !ui.is_enabled() {
        theme.disabled
    } else if response.hovered() || response.has_focus() {
        theme.text
    } else {
        theme.secondary
    };
    icon.paint(ui, response.rect.center(), CHEVRON, color);
}

/// A small button at the end of the label of numbers that can keep their proportions.
/// Returns whether it was clicked.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `line` - The one of the label. It comes from [`next_line`](crate::next_line).
/// * `name` - What the button does.
/// * `is_on` - Whether the numbers keep their proportions.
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
