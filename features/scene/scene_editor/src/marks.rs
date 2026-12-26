//! The objects without a mesh that plugins show in the view.

use editor_api::PanelContext;
use editor_api::egui::{Color32, Pos2, Rgba, Shape, Ui};
use editor_api::ui_kit::{Theme, view};
use engine_api::ecs::Entity;
use scene_editor_types::{Projection, ViewMarks};

/// How far from a line the mouse can be, in points.
const REACH: f32 = 6.0;

/// What is on the screen.
pub struct Marks(Vec<ShownMark>);

/// A mark on the screen.
struct ShownMark {
    entity: Entity,
    color: Option<Color32>,
    lines: Vec<[Pos2; 2]>,
}

impl Marks {
    /// Asks the plugins for the marks of the scene, and puts them on the screen.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `projection` - How the view shows the world.
    pub fn read(ctx: &PanelContext, projection: &Projection) -> Self {
        let selected = ctx.selection.entities();
        let marks = ctx.extensions.get::<ViewMarks>();
        let marks = marks.filter_map(|it| it.call(|it| it.marks(ctx.world, selected)));
        let marks = marks.flatten().map(|mark| {
            let lines = mark.lines.iter();
            let lines = lines.filter_map(|ends| projection.line(*ends));
            let color = mark.color.map(|color| {
                let [red, green, blue] = color.to_array();
                Color32::from(Rgba::from_rgb(red, green, blue))
            });
            ShownMark {
                entity: mark.entity,
                color,
                lines: lines.collect(),
            }
        });
        Self(marks.collect())
    }

    /// The entity whose mark is under the mouse.
    ///
    /// # Arguments
    ///
    /// * `pointer` - Where the mouse is.
    pub fn at(&self, pointer: Pos2) -> Option<Entity> {
        let distances = self.0.iter().map(|mark| {
            let distances = mark.lines.iter().map(|ends| distance(pointer, *ends));
            (mark.entity, distances.fold(f32::INFINITY, f32::min))
        });
        let closest = distances.min_by(|(_, a), (_, b)| a.total_cmp(b));
        closest.filter(|(_, it)| *it <= REACH).map(|(it, _)| it)
    }

    /// Draws the marks. Those of what is selected or under the mouse stand out.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - What the panel can read and change.
    pub fn show(&self, ui: &Ui, ctx: &PanelContext) {
        let usual = Theme::of(ui).text.gamma_multiply(0.6);
        for mark in &self.0 {
            let is_hovered = ctx.selection.hovered() == Some(mark.entity);
            let stroke = match ctx.selection.contains(mark.entity) {
                true => (1.5, view::SELECTION),
                false if is_hovered => (1.5, Theme::of(ui).text),
                false => mark.color.map_or((1.0, usual), |color| (1.5, color)),
            };
            let shapes = mark
                .lines
                .iter()
                .map(|ends| Shape::line_segment(*ends, stroke));
            ui.painter().extend(shapes);
        }
    }
}

/// How far a point is from a segment.
///
/// # Arguments
///
/// * `point` - The point.
/// * `start` - An end of the segment.
/// * `end` - The other one.
fn distance(point: Pos2, [start, end]: [Pos2; 2]) -> f32 {
    let along = end - start;
    let length = along.length_sq().max(f32::EPSILON);
    let ratio = (point - start).dot(along) / length;
    point.distance(start + along * ratio.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;

    #[test]
    fn the_distance_stops_at_the_ends_of_a_line() {
        let line = [pos2(0.0, 0.0), pos2(10.0, 0.0)];
        assert_eq!(distance(pos2(5.0, 3.0), line), 3.0);
        assert_eq!(distance(pos2(13.0, 4.0), line), 5.0);
        assert_eq!(distance(pos2(3.0, 4.0), [line[0]; 2]), 5.0);
    }
}
