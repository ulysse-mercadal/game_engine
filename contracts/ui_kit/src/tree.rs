use crate::paint::{line_text, outline, pill};
use crate::{CHEVRON, Icon, SMALL, Theme, size, tr};
use egui::{Align2, FontId, Id, Rect, Response, Role, Sense, Ui, Vec2, WidgetInfo, pos2, vec2};

/// A row of a tree.
pub struct TreeRow<'a> {
    pub depth: usize,
    pub icon: Icon,
    pub label: &'a str,
    /// `None` for a row that has nothing below.
    pub is_open: Option<bool>,
    pub is_selected: bool,
    /// The same thing is under the mouse somewhere else.
    pub is_hovered: bool,
    /// Something that is dragged would go below this row.
    pub is_target: bool,
    /// It has no effect for now, such as an object that is not drawn.
    pub is_dimmed: bool,
    /// Whether the eye is open. `None` for a row without one.
    pub is_visible: Option<bool>,
}

/// What the user did with a row.
pub struct RowResponse {
    /// Of the whole row. It can be clicked and dragged.
    pub row: Response,
    /// Where the label is.
    pub label: Rect,
    /// The chevron was clicked.
    pub is_toggled: bool,
    /// The eye was clicked.
    pub is_eye_clicked: bool,
}

impl TreeRow<'_> {
    /// Draws the row.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `id` - The id of the row.
    pub fn show(&self, ui: &mut Ui, id: Id) -> RowResponse {
        let theme = Theme::of(ui);
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), size::ROW));
        let row = ui.interact(area, id, Sense::click_and_drag());
        row.widget_info(|| WidgetInfo::selected(Role::Button, true, self.is_selected, self.label));
        let ink = if self.is_selected {
            pill(ui, area, theme.selection);
            theme.on_selection
        } else {
            if row.hovered() || self.is_hovered {
                pill(ui, area, theme.thin_line);
            }
            if self.is_dimmed {
                theme.muted
            } else {
                theme.text
            }
        };
        if self.is_target {
            pill(ui, area, theme.drop);
            outline(ui, area, (1.0, theme.green_text));
        }
        if row.has_focus() {
            outline(ui, area, theme.focus());
        }
        let left = area.left() + size::INDENT * self.depth as f32;
        let middle = area.center().y;
        let is_toggled = self.chevron(ui, id, pos2(left + 14.0, middle));
        self.icon.paint(ui, pos2(left + 33.0, middle), SMALL, ink);
        let is_eye_clicked = self.eye(ui, id, area, &row);
        let end = area.right()
            - if self.is_visible.is_some() {
                30.0
            } else {
                10.0
            };
        let label = area.with_min_x(left + 46.0).with_max_x(end);
        let font = FontId::proportional(12.0);
        let shown = line_text(ui, label, self.label, font, ink, Align2::LEFT_CENTER);
        let row = match shown.is_cut {
            true => row.on_hover_text(self.label),
            false => row,
        };
        RowResponse {
            row,
            label,
            is_toggled,
            is_eye_clicked,
        }
    }

    /// Draws the eye that shows or hides something. While the thing is visible, the eye is
    /// only drawn if the row is selected or under the mouse, or if the eye has the
    /// keyboard. Returns whether it was clicked.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `id` - The id of the row.
    /// * `area` - The row.
    /// * `row` - What the user does with the row.
    fn eye(&self, ui: &Ui, id: Id, area: Rect, row: &Response) -> bool {
        let Some(is_visible) = self.is_visible else {
            return false;
        };
        let theme = Theme::of(ui);
        let center = pos2(area.right() - 17.0, area.center().y);
        let place = Rect::from_center_size(center, Vec2::splat(20.0));
        let response = ui.interact(place, id.with("eye"), Sense::click());
        let (icon, action) = match is_visible {
            true => (Icon::Visible, tr("Hide")),
            false => (Icon::Hidden, tr("Show")),
        };
        let name = format!("{action} {}", self.label);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let is_wanted = row.contains_pointer() || self.is_selected || response.has_focus();
        if is_wanted || !is_visible {
            let color = match (self.is_selected, response.hovered()) {
                (true, _) => theme.on_selection,
                (false, true) => theme.text,
                (false, false) => theme.secondary,
            };
            icon.paint(ui, center, SMALL, color);
        }
        response.on_hover_text(action).clicked()
    }

    /// Draws the arrow that folds or unfolds what is below the row. Returns whether it was
    /// clicked.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `id` - The id of the row.
    /// * `center` - The middle of the arrow.
    fn chevron(&self, ui: &Ui, id: Id, center: egui::Pos2) -> bool {
        let Some(is_open) = self.is_open else {
            return false;
        };
        let theme = Theme::of(ui);
        let (icon, action) = match is_open {
            true => (Icon::ChevronDown, tr("Fold")),
            false => (Icon::ChevronRight, tr("Unfold")),
        };
        let area = Rect::from_center_size(center, Vec2::splat(18.0));
        let response = ui.interact(area, id.with("chevron"), Sense::click());
        let name = format!("{action} {}", self.label);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
        let color = if self.is_selected {
            theme.on_selection
        } else if response.hovered() {
            theme.text
        } else {
            theme.secondary
        };
        icon.paint(ui, center, CHEVRON, color);
        response.clicked()
    }
}
