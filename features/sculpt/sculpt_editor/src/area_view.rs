use crate::area::SculptArea;
use crate::gesture::{Drawn, Gesture, Use, follow};
use crate::hand::Hand;
use crate::size::BrushSize;
use editor_api::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2};
use editor_api::ui_kit::{tr, view};
use sculpt_editor_types::{AreaShape, AreaTool};
use sculpt_types::AreaStart;

/// How far from a line the side that counts is lit.
const LIT: f32 = 48.0;

impl Hand<'_, '_> {
    /// Lets the user draw a part of the view, and does what the tool does to it. Returns whether the mouse is for the
    /// tool.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the mouse.
    /// * `tool` - The tool.
    /// * `is_ready` - Whether the surface is the one of the mesh.
    pub fn draw_area(&mut self, ui: &Ui, tool: &AreaTool, is_ready: bool) -> bool {
        let shape = tool.shape(self.settings.area.shape);
        let use_of = Use {
            object: self.target.object,
            tool: tool.id,
            shape,
            has_opposite: tool.has_opposite,
        };
        let gesture = &mut self.sculpting.gesture;
        let was_drawing = gesture.is_some();
        if let Some(drawn) = follow(ui, self.ctx.view, use_of, gesture) {
            let is_line = shape == AreaShape::Line;
            let start = self.start_of(tool, &drawn);
            let settings = &self.settings.area;
            let options = settings.options(tool).iter();
            let points = drawn.outline.iter().map(|point| {
                let ray = self.ctx.projection.ray(*point);
                ray.origin + ray.direction
            });
            let action = SculptArea {
                object: Some(self.target.object),
                tool: tool.id.to_owned(),
                outline: points.collect(),
                view: self.view(),
                is_limited: is_line && settings.is_limited,
                is_outside: !is_line && settings.is_outside,
                is_front_only: settings.is_front_only && !tool.is_volume,
                start,
                options: options.map(|it| *it as u32).collect(),
                is_opposite: drawn.is_opposite,
                symmetry: self.settings.symmetry,
            };
            self.ctx.commands.act_late(&action);
        }
        let Some(gesture) = &self.sculpting.gesture else {
            self.point(ui, is_ready);
            return was_drawing;
        };
        self.ctx.commands.hold_shortcuts();
        let painter = ui.painter_at(self.ctx.view.rect);
        draw(&painter, gesture, self.settings.area.is_limited);
        true
    }

    /// Where the user started to draw on the surface, for a tool that uses it. If they started beside it, it is in the
    /// middle of the outline, or at its first point that is on the surface. It reaches as far as the brush.
    ///
    /// # Arguments
    ///
    /// * `tool` - The tool.
    /// * `drawn` - What they drew.
    fn start_of(&mut self, tool: &AreaTool, drawn: &Drawn) -> Option<AreaStart> {
        let brush = self.settings.kind(self.ctx.extensions);
        let brush = brush.filter(|_| tool.is_volume)?;
        let size = self.settings.size(&brush);
        let middle = Rect::from_points(&drawn.outline).center();
        let mut places = [drawn.start, middle]
            .into_iter()
            .chain(drawn.outline.iter().copied());
        let cursor = places.find_map(|place| self.cursor(place, &size))?;
        Some(AreaStart {
            place: cursor.center,
            normal: cursor.normal,
            reach: cursor.radius,
        })
    }

    /// Remembers the face below the mouse, and does the commands whose shortcuts were just pressed.
    ///
    /// # Arguments
    ///
    /// * `ui` - What has the keyboard.
    /// * `is_ready` - Whether the surface is the one of the mesh. Otherwise nothing is below the mouse.
    pub fn point(&mut self, ui: &Ui, is_ready: bool) {
        let Some(pointer) = self.ctx.view.hover_pos() else {
            return;
        };
        let pointer = Some(pointer).filter(|_| is_ready);
        let cursor = pointer.and_then(|place| self.cursor(place, &BrushSize::default()));
        if let Some(cursor) = cursor {
            self.sculptor.point(cursor.face);
        }
        self.run_shortcuts(ui, pointer);
    }
}

/// What the user can do while they draw.
///
/// # Arguments
///
/// * `tool` - The tool that they hold.
/// * `shape` - What they draw.
pub fn help(tool: &AreaTool, shape: AreaShape) -> &'static str {
    match (shape, tool.has_opposite) {
        (AreaShape::Line, true) => {
            tr("Ctrl does the opposite, F changes the side, Space moves the line")
        }
        (AreaShape::Line, false) => {
            tr("F changes the side, Ctrl turns step by step, Space moves the line")
        }
        (AreaShape::Polygon, _) => tr("Enter closes, Backspace takes the last point back"),
        (AreaShape::Box | AreaShape::Lasso, true) => {
            tr("Ctrl does the opposite, Space moves the outline")
        }
        (AreaShape::Box | AreaShape::Lasso, false) => tr("Space moves the outline"),
    }
}

/// Shows what the user draws.
///
/// # Arguments
///
/// * `painter` - What draws over the view.
/// * `gesture` - What they draw.
/// * `is_limited` - Whether a line stops at its ends.
fn draw(painter: &Painter, gesture: &Gesture, is_limited: bool) {
    let outline = gesture.outline();
    let ink = Stroke::new(1.5, view::SELECTION);
    let [start, end] = outline[..] else {
        let shade = Stroke::new(3.5, Color32::from_black_alpha(120));
        for ink in [shade, ink] {
            painter.add(Shape::closed_line(outline.clone(), ink));
        }
        return;
    };
    let way = (end - start).normalized();
    let far = painter.clip_rect().size().length();
    let ends = match is_limited {
        true => [start, end],
        false => [start - way * far, end + way * far],
    };
    painter.add(lit(ends, Vec2::new(-way.y, way.x) * LIT));
    painter.line_segment(ends, ink);
    for end in [start, end] {
        painter.circle_filled(end, 3.0, view::SELECTION);
    }
}

/// A light beside a line, that gets weaker away from it.
///
/// # Arguments
///
/// * `ends` - The ends of the line.
/// * `side` - Where the light goes, and how far.
fn lit(ends: [Pos2; 2], side: Vec2) -> Mesh {
    let mut mesh = Mesh::default();
    let color = view::SELECTION.gamma_multiply(0.4);
    for end in ends {
        mesh.colored_vertex(end, color);
        mesh.colored_vertex(end + side, Color32::TRANSPARENT);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    mesh
}
