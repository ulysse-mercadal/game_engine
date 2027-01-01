//! The objects without a mesh that plugins show in the view.

use editor_api::PanelContext;
use editor_api::egui::{Color32, Pos2, Rgba, Shape, Ui};
use editor_api::ui_kit::{Theme, view};
use engine_api::ecs::{ChildOf, Entity};
use scene_editor_types::{Projection, ViewMarks, distance_to_line};
use scene_types::{Hidden, LeftOut};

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
    /// Asks the plugins for the marks of the scene, and puts them on the screen. Those of hidden objects
    /// are left out.
    ///
    /// # Arguments
    ///
    /// * `ctx` - What the panel can read and change.
    /// * `projection` - How the view shows the world.
    pub fn read(ctx: &PanelContext, projection: &Projection) -> Self {
        let selected = ctx.selection.entities();
        let marks = ctx.extensions.get::<ViewMarks>();
        let marks = marks.filter_map(|it| it.call(|it| it.marks(ctx.world, selected)));
        let children = |entity| ctx.world.sources::<ChildOf>(entity);
        let hidden = Hidden::spread(&ctx.world.query(), children);
        let left_out = ctx.session.get::<LeftOut>();
        let is_left_out = |it: &Entity| left_out.is_some_and(|left_out| left_out.0.contains(it));
        let is_hidden = |it: &Entity| hidden.contains(it) || is_left_out(it);
        let marks = marks.flatten().filter(|mark| !is_hidden(&mark.entity));
        let marks = marks.map(|mark| {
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
            let distances = mark
                .lines
                .iter()
                .map(|ends| distance_to_line(pointer, *ends));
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
