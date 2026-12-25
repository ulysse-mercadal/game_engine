use crate::shape::Shape;
use editor_api::egui::{Color32, Mesh, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use editor_api::ui_kit::Theme;
use glam::Vec2;
use material_editor_types::ImagePlace;

/// More points than this are only drawn when the user looks closer.
const MAX_POINTS: usize = 5_000;
/// Past this many, only the lines that matter are drawn.
const MAX_LINES: usize = 60_000;

/// Draws the faces over the image, with their points at these places.
///
/// # Arguments
///
/// * `ui` - Where the panel is drawn.
/// * `place` - Where the image is on the screen.
/// * `shape` - What the panel shows of the mesh.
/// * `places` - Where each point of the shape is, in texture coordinates. A gesture may have moved
///   them.
pub fn draw(ui: &Ui, place: &ImagePlace, shape: &Shape, places: &[Vec2]) {
    let painter = ui.painter_at(place.area);
    let border = Stroke::new(1.0, Theme::of(ui).outline);
    painter.rect_stroke(place.rect(), 0.0, border, StrokeKind::Outside);
    let drawing = Drawing {
        shape,
        area: place.area,
        points: places.iter().map(|uv| place.on_screen(*uv)).collect(),
        theme: Theme::of(ui),
    };
    painter.add(drawing.faces());
    painter.add(drawing.lines());
    drawing.dots(|center, radius, color| {
        painter.circle(center, radius, color, Stroke::new(1.0, Color32::BLACK));
    });
}

struct Drawing<'a> {
    shape: &'a Shape,
    /// What the user sees.
    area: Rect,
    /// On the screen.
    points: Vec<Pos2>,
    theme: &'a Theme,
}

impl Drawing<'_> {
    /// Whether the user selected a point.
    ///
    /// # Arguments
    ///
    /// * `point` - Its number in the shape.
    fn is_selected(&self, point: u32) -> bool {
        self.shape.selected[point as usize]
    }

    /// Those that are selected.
    fn faces(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let color = self.theme.green.gamma_multiply(0.25);
        for triangle in &self.shape.triangles {
            if triangle.iter().all(|point| self.is_selected(*point)) {
                let first = mesh.vertices.len() as u32;
                for point in triangle {
                    mesh.colored_vertex(self.points[*point as usize], color);
                }
                mesh.add_triangle(first, first + 1, first + 2);
            }
        }
        mesh
    }

    /// In a single shape, since there may be many.
    fn lines(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let sides = self.shape.points.sides();
        let is_crowded = sides.len() > MAX_LINES;
        for side in sides {
            let ends = side.points.map(|point| self.points[point as usize]);
            if !Rect::from_two_pos(ends[0], ends[1]).intersects(self.area) {
                continue;
            }
            let is_selected = side.points.into_iter().all(|it| self.is_selected(it));
            let (width, color) = match (is_selected, side.is_cut) {
                (true, _) => (2.0, self.theme.green),
                (false, true) => (1.5, self.theme.warning),
                (false, false) if is_crowded => continue,
                (false, false) => (1.0, Color32::from_white_alpha(130)),
            };
            add_line(&mut mesh, ends, width, color);
        }
        mesh
    }

    /// Draws the points that are seen, unless there are too many.
    ///
    /// # Arguments
    ///
    /// * `draw` - Draws a point from its place on the screen, its radius and its color.
    fn dots(&self, mut draw: impl FnMut(Pos2, f32, Color32)) {
        let points = self.points.iter().zip(0..);
        let seen = points.filter(|(it, _)| self.area.contains(**it));
        if seen.clone().take(MAX_POINTS + 1).count() > MAX_POINTS {
            return;
        }
        for (center, point) in seen {
            let is_pinned = self.shape.pinned[point as usize];
            let color = match () {
                () if self.is_selected(point) => self.theme.green,
                () if is_pinned => self.theme.error,
                () => Color32::WHITE,
            };
            draw(*center, if is_pinned { 4.0 } else { 2.5 }, color);
        }
    }
}

/// Adds a line whose sides fade, to look smooth.
///
/// # Arguments
///
/// * `mesh` - The triangles to add it to.
/// * `from` - One end, on the screen.
/// * `to` - The other end.
/// * `width` - In points of the screen.
/// * `color` - In the middle of the line.
fn add_line(mesh: &mut Mesh, [from, to]: [Pos2; 2], width: f32, color: Color32) {
    let along = (to - from).normalized();
    let across = vec2(-along.y, along.x);
    let first = mesh.vertices.len() as u32;
    let (inside, outside) = ((width - 1.0) / 2.0, (width + 1.0) / 2.0);
    for end in [from, to] {
        for (away, color) in [
            (-outside, Color32::TRANSPARENT),
            (-inside, color),
            (inside, color),
            (outside, Color32::TRANSPARENT),
        ] {
            let place = end + across * away;
            mesh.colored_vertex(pos2(place.x, place.y), color);
        }
    }
    for band in first..first + 3 {
        mesh.add_triangle(band, band + 1, band + 4);
        mesh.add_triangle(band + 1, band + 4, band + 5);
    }
}
