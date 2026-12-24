use crate::paint::line_text;
use crate::{Icon, Theme};
use egui::{
    Align2, Color32, FontId, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, TextureId, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};

const RADIUS: f32 = 9.0;
/// Below the picture.
const LABEL_HEIGHT: f32 = 22.0;
const ICON: f32 = 30.0;

/// A picture with a name below, in a grid.
pub struct Tile<'a> {
    pub label: &'a str,
    /// While there is no picture.
    pub icon: Icon,
    pub picture: Option<TextureId>,
    pub is_selected: bool,
}

impl Tile<'_> {
    /// Space that a tile takes.
    pub fn space(width: f32) -> Vec2 {
        vec2(width, width + LABEL_HEIGHT)
    }

    /// It can be clicked and dragged.
    pub fn show(&self, ui: &mut Ui, id: Id, width: f32) -> Response {
        let theme = Theme::of(ui);
        let (_, area) = ui.allocate_space(Self::space(width));
        let response = ui.interact(area, id, Sense::click_and_drag());
        response
            .widget_info(|| WidgetInfo::selected(Role::Button, true, self.is_selected, self.label));
        let painter = ui.painter();
        if self.is_selected {
            painter.rect_filled(area, RADIUS, theme.selection);
        }
        let square = Rect::from_min_size(area.min, Vec2::splat(width));
        let fill = match response.hovered() {
            true => theme.field_hover,
            false => theme.field,
        };
        painter.rect_filled(square, RADIUS, fill);
        match self.picture {
            Some(picture) => {
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                painter.image(picture, square.shrink(3.0), whole, Color32::WHITE);
            }
            None => {
                let ink = theme.secondary;
                self.icon.paint(ui, square.center(), ICON, ink);
            }
        }
        if response.has_focus() {
            let line: Stroke = theme.focus();
            ui.painter()
                .rect_stroke(area, RADIUS, line, StrokeKind::Inside);
        }
        let label = area.with_min_y(square.bottom()).shrink2(vec2(4.0, 0.0));
        let ink = match self.is_selected {
            true => theme.on_selection,
            false => theme.secondary,
        };
        let font = FontId::proportional(11.0);
        let shown = line_text(ui, label, self.label, font, ink, Align2::CENTER_CENTER);
        match shown.is_cut {
            true => response.on_hover_text(self.label),
            false => response,
        }
    }
}
