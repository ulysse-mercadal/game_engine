use editor_api::egui::{Align2, Color32, FontId, Painter, Pos2, Stroke, Ui, vec2};
use glam::Vec3;
use scene_editor_types::{Projection, ToolContext};

/// Draws over the image, with a dark border for lines to be seen on any color. Places are those of the
/// world.
pub struct Sketch<'a> {
    painter: Painter,
    projection: &'a Projection,
    pub color: Color32,
}

impl<'a> Sketch<'a> {
    /// The most visible color, for what the user draws.
    pub const DRAWN: Color32 = Color32::from_rgb(255, 184, 66);
    /// For what will not change.
    pub const STILL: Color32 = Color32::WHITE;

    /// Something to draw with in a view.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - Where the user works.
    /// * `color` - The color of the lines.
    pub fn new(ui: &Ui, ctx: &ToolContext<'a>, color: Color32) -> Self {
        Self {
            painter: ui.painter_at(ctx.view.rect),
            projection: ctx.projection,
            color,
        }
    }

    /// Draws a line.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its ends.
    pub fn line(&self, ends: [Vec3; 2]) {
        if let Some(ends) = self.projection.line(ends) {
            self.on_screen(ends);
        }
    }

    /// Draws a line on the screen.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its ends.
    pub fn on_screen(&self, ends: [Pos2; 2]) {
        let border = Stroke::new(3.5, Color32::from_black_alpha(140));
        self.painter.line_segment(ends, border);
        self.painter
            .line_segment(ends, Stroke::new(1.5, self.color));
    }

    /// Draws a line that goes from point to point.
    ///
    /// # Arguments
    ///
    /// * `points` - The points.
    pub fn path(&self, points: &[Vec3]) {
        for ends in points.windows(2) {
            self.line([ends[0], ends[1]]);
        }
    }

    /// Draws a point.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
    /// * `radius` - Its size, in points of the screen.
    pub fn dot(&self, place: Vec3, radius: f32) {
        if let Some(center) = self.projection.point(place) {
            let border = Color32::from_black_alpha(140);
            self.painter.circle_filled(center, radius + 1.0, border);
            self.painter.circle_filled(center, radius, self.color);
        }
    }

    /// Writes something beside a point.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the point is.
    /// * `text` - What to write.
    pub fn text(&self, place: Vec3, text: &str) {
        let Some(center) = self.projection.point(place) else {
            return;
        };
        let font = FontId::proportional(12.0);
        let layout = self
            .painter
            .layout_no_wrap(text.to_owned(), font, self.color);
        let area = Align2::CENTER_CENTER.anchor_size(center, layout.size());
        let around = area.expand2(vec2(6.0, 3.0));
        self.painter
            .rect_filled(around, 5.0, Color32::from_black_alpha(170));
        self.painter.galley(area.min, layout, self.color);
    }
}
