use editor_api::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2, vec2,
};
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
        Self::over(ui.painter_at(ctx.view.rect), ctx.projection, color)
    }

    /// The same over any image of a world.
    ///
    /// # Arguments
    ///
    /// * `painter` - What draws where the image is.
    /// * `projection` - How the image shows the world.
    /// * `color` - The color of the lines.
    pub fn over(painter: Painter, projection: &'a Projection, color: Color32) -> Self {
        Self {
            painter,
            projection,
            color,
        }
    }

    /// Draws a line.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its ends.
    pub fn line(&self, ends: [Vec3; 2]) {
        self.path(&ends);
    }

    /// Draws a line on the screen.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its ends.
    pub fn on_screen(&self, ends: [Pos2; 2]) {
        self.lines(&[ends]);
    }

    /// Draws lines on the screen, with their borders below all of them.
    ///
    /// # Arguments
    ///
    /// * `lines` - The ends of each line.
    pub fn lines(&self, lines: &[[Pos2; 2]]) {
        let border = Stroke::new(3.5, Color32::from_black_alpha(140));
        for stroke in [border, Stroke::new(1.5, self.color)] {
            let lines = lines.iter().map(|ends| Shape::line_segment(*ends, stroke));
            self.painter.extend(lines);
        }
    }

    /// Draws a line that goes from point to point.
    ///
    /// # Arguments
    ///
    /// * `points` - The points.
    pub fn path(&self, points: &[Vec3]) {
        let lines = points.windows(2);
        let lines = lines.filter_map(|ends| self.projection.line([ends[0], ends[1]]));
        self.lines(&lines.collect::<Vec<_>>());
    }

    /// Draws a thick line with an arrow at its end, as the handles of the objects of a scene.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its ends.
    pub fn arrow(&self, ends: [Vec3; 2]) {
        const LENGTH: f32 = 14.0;
        const HALF: f32 = 5.6;
        const WIDTH: f32 = 2.5;
        let Some([start, end]) = self.projection.line(ends) else {
            return;
        };
        let forward = (end - start).normalized() * LENGTH;
        let side = forward.rot90() * (HALF / LENGTH);
        let base = end - forward;
        let line = Stroke::new(WIDTH, self.color);
        self.painter.line_segment([start, base], line);
        self.fill(vec![end, base + side, base - side], self.color);
    }

    /// Draws a thick line with a square at its end.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its ends.
    pub fn lever(&self, ends: [Vec3; 2]) {
        const HALF: f32 = 6.0;
        if let Some([start, end]) = self.projection.line(ends) {
            let line = Stroke::new(2.5, self.color);
            self.painter.line_segment([start, end], line);
            let square = Rect::from_center_size(end, Vec2::splat(2.0 * HALF));
            self.painter.rect_filled(square, 0.0, self.color);
        }
    }

    /// Draws a thick line with a round button at its end, that has a plus sign.
    ///
    /// # Arguments
    ///
    /// * `ends` - Its ends.
    /// * `radius` - The size of the button, in points of the screen.
    pub fn stem(&self, ends: [Vec3; 2], radius: f32) {
        const SIGN: f32 = 0.45;
        const INK: Color32 = Color32::from_rgb(18, 18, 18);
        let Some([start, end]) = self.projection.line(ends) else {
            return;
        };
        self.painter
            .line_segment([start, end], Stroke::new(3.0, self.color));
        self.painter.circle_filled(end, radius, self.color);
        for arm in [vec2(radius * SIGN, 0.0), vec2(0.0, radius * SIGN)] {
            let line = [end - arm, end + arm];
            self.painter.line_segment(line, Stroke::new(2.0, INK));
        }
    }

    /// Fills a flat shape without hollows, and lets what is behind be seen.
    ///
    /// # Arguments
    ///
    /// * `corners` - The points around it.
    pub fn area(&self, corners: &[Vec3]) {
        let corners = corners.iter().map(|corner| self.projection.point(*corner));
        if let Some(corners) = corners.collect::<Option<Vec<_>>>() {
            self.fill(corners, self.color.gamma_multiply(0.5));
        }
    }

    /// Fills a shape of the screen.
    ///
    /// # Arguments
    ///
    /// * `corners` - The points around it.
    /// * `color` - The color inside.
    fn fill(&self, corners: Vec<Pos2>, color: Color32) {
        let line = Stroke::new(1.0, self.color);
        self.painter
            .add(Shape::convex_polygon(corners, color, line));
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

    /// Draws a small square.
    ///
    /// # Arguments
    ///
    /// * `place` - Where its middle is.
    /// * `half` - Half of its side, in points of the screen.
    pub fn square(&self, place: Vec3, half: f32) {
        if let Some(center) = self.projection.point(place) {
            let border = Color32::from_black_alpha(140);
            for (half, color) in [(half + 1.0, border), (half, self.color)] {
                let square = Rect::from_center_size(center, Vec2::splat(2.0 * half));
                self.painter.rect_filled(square, 0.0, color);
            }
        }
    }

    /// Writes something beside a point.
    ///
    /// # Arguments
    ///
    /// * `place` - Where the point is.
    /// * `text` - What to write.
    pub fn text(&self, place: Vec3, text: &str) {
        if let Some(center) = self.projection.point(place) {
            self.text_on_screen(center, text);
        }
    }

    /// Writes something above the mouse, on its right. It stays in the view.
    ///
    /// # Arguments
    ///
    /// * `mouse` - Where the mouse is.
    /// * `text` - What to write.
    pub fn beside_mouse(&self, mouse: Pos2, text: &str) {
        const AWAY: Vec2 = vec2(18.0, -22.0);
        const INSIDE: Vec2 = vec2(9.0, 5.0);
        const MARGIN: f32 = 4.0;
        const FILL: Color32 = Color32::from_rgba_premultiplied(11, 11, 13, 224);
        let font = FontId::proportional(12.5);
        let layout = self
            .painter
            .layout_no_wrap(text.to_owned(), font, self.color);
        let size = layout.size() + 2.0 * INSIDE;
        let view = self.painter.clip_rect().shrink(MARGIN);
        let corner = mouse + AWAY - vec2(0.0, size.y / 2.0);
        let last = (view.max - size).max(view.min);
        let area = Rect::from_min_size(corner.clamp(view.min, last), size);
        self.painter.rect_filled(area, size.y / 2.0, FILL);
        self.painter.galley(area.min + INSIDE, layout, self.color);
    }

    /// Writes something on the screen.
    ///
    /// # Arguments
    ///
    /// * `center` - The middle of the text.
    /// * `text` - What to write.
    pub fn text_on_screen(&self, center: Pos2, text: &str) {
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
