use crate::paint::{image_shape, line_text};
use crate::{Icon, Theme};
use egui::{
    Align2, FontId, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, TextureId, Ui, Vec2,
    WidgetInfo, vec2,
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
    /// The space that a tile takes.
    ///
    /// # Arguments
    ///
    /// * `width` - The width of the tile.
    pub fn space(width: f32) -> Vec2 {
        vec2(width, width + LABEL_HEIGHT)
    }

    /// Draws the tile, which can be clicked and dragged.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `id` - The id of the tile.
    /// * `width` - Its width.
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
                let place = square.shrink(3.0);
                painter.add(image_shape(picture, place, RADIUS - 3.0));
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
