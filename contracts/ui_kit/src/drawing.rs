use crate::{Theme, view};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Ui, pos2, vec2};

/// The length of the sides of the grid that a [`Drawing`] is on.
pub const DRAWING: f32 = 44.0;

/// A small picture that shows what a choice does. Places are on a grid of [`DRAWING`] units, from its top left
/// corner.
pub struct Drawing {
    painter: Painter,
    start: Pos2,
    scale: f32,
    /// The colors of the lines and of the shapes.
    pub theme: Theme,
}

impl Drawing {
    /// What marks the point or the side that counts.
    pub const MARK: Color32 = view::SELECTION;
    /// What moves.
    pub const MOTION: Color32 = Color32::from_rgb(0xFF, 0xB1, 0x3D);
    /// The width of the usual lines.
    const LINE: f32 = 1.4;

    /// A picture that fills a square.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `area` - The square.
    pub fn new(ui: &Ui, area: Rect) -> Self {
        Self {
            painter: ui.painter().clone(),
            start: area.min,
            scale: area.width() / DRAWING,
            theme: *Theme::of(ui),
        }
    }

    /// Where a place of the grid is in the window.
    ///
    /// # Arguments
    ///
    /// * `x` - From the left.
    /// * `y` - From the top.
    fn at(&self, [x, y]: [f32; 2]) -> Pos2 {
        self.start + vec2(x, y) * self.scale
    }

    /// Draws a line through places.
    ///
    /// # Arguments
    ///
    /// * `places` - The places.
    /// * `color` - Its color.
    pub fn line(&self, places: &[[f32; 2]], color: Color32) {
        let places = places.iter().map(|place| self.at(*place)).collect();
        let stroke = Stroke::new(Self::LINE * self.scale, color);
        self.painter.add(Shape::line(places, stroke));
    }

    /// Draws a line made of short ones.
    ///
    /// # Arguments
    ///
    /// * `places` - What it goes through.
    /// * `color` - Its color.
    pub fn dashes(&self, places: &[[f32; 2]], color: Color32) {
        const DASH: f32 = 3.0;
        let places: Vec<_> = places.iter().map(|place| self.at(*place)).collect();
        let stroke = Stroke::new(Self::LINE * self.scale, color);
        let dash = DASH * self.scale;
        self.painter
            .extend(Shape::dashed_line(&places, stroke, dash, dash));
    }

    /// Draws a shape without hollows.
    ///
    /// # Arguments
    ///
    /// * `corners` - Its corners.
    /// * `fill` - The color inside.
    /// * `line` - The color of its outline.
    pub fn shape(&self, corners: &[[f32; 2]], fill: Color32, line: Color32) {
        let corners = corners.iter().map(|place| self.at(*place)).collect();
        let stroke = Stroke::new(Self::LINE * self.scale, line);
        self.painter
            .add(Shape::convex_polygon(corners, fill, stroke));
    }

    /// Draws a turned square, with the usual colors unless it is chosen.
    ///
    /// # Arguments
    ///
    /// * `center` - Its middle.
    /// * `side` - The length of its sides.
    /// * `turn` - How much it is turned, in radians.
    /// * `is_chosen` - Whether its outline is green.
    pub fn square(&self, center: [f32; 2], side: f32, turn: f32, is_chosen: bool) {
        let half = side / 2.0;
        let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
        let corners = corners.map(|corner| turned(corner, turn, center));
        let line = match is_chosen {
            true => Self::MARK,
            false => self.theme.secondary,
        };
        self.shape(&corners, self.theme.hover, line);
    }

    /// Draws a disk.
    ///
    /// # Arguments
    ///
    /// * `center` - Its middle.
    /// * `radius` - Its radius.
    /// * `color` - Its color.
    pub fn dot(&self, center: [f32; 2], radius: f32, color: Color32) {
        self.painter
            .circle_filled(self.at(center), radius * self.scale, color);
    }

    /// Draws an arrow.
    ///
    /// # Arguments
    ///
    /// * `start` - Where it starts.
    /// * `end` - Where its line ends. The point is a bit further.
    /// * `color` - Its color.
    pub fn arrow(&self, start: [f32; 2], end: [f32; 2], color: Color32) {
        const WIDTH: f32 = 2.2;
        const POINT: f32 = 4.5;
        const HALF: f32 = 3.2;
        let (start, end) = (self.at(start), self.at(end));
        let along = (end - start).normalized() * self.scale;
        self.painter
            .line_segment([start, end], (WIDTH * self.scale, color));
        let corners = vec![
            end + along * POINT,
            end + along.rot90() * HALF,
            end - along.rot90() * HALF,
        ];
        self.painter
            .add(Shape::convex_polygon(corners, color, Stroke::NONE));
    }
}

/// A place that turns around the start of a grid, then moves.
///
/// # Arguments
///
/// * `place` - The place.
/// * `turn` - How much it turns, in radians, clockwise on the screen.
/// * `center` - How far it moves.
pub fn turned(place: [f32; 2], turn: f32, center: [f32; 2]) -> [f32; 2] {
    let place = pos2(place[0], place[1]).to_vec2();
    let (sin, cos) = turn.sin_cos();
    [
        place.x * cos - place.y * sin + center[0],
        place.x * sin + place.y * cos + center[1],
    ]
}
