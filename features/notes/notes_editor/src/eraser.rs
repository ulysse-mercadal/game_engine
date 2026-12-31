use crate::actions::RedrawNotes;
use crate::lessons;
use crate::marks::{Seen, visible};
use edit_mesh_types::EditMesh;
use editor_api::egui::{Color32, Id, Key, Pos2, Stroke as Line, Ui};
use editor_api::ui_kit::Icon;
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use glam::Vec3;
use modeling_editor_types::{
    Drawn, MeshTool, MeshToolContext, MeshToolLook, ToolStep, families, sections,
};
use notes_types::Stroke;
use scene_editor_types::{Projection, distance_to_line};

/// How far from the mouse notes disappear, in points of the screen.
const RADIUS: f32 = 12.0;
/// How far apart the points of a line are looked at, in points of the screen.
const STEP: f32 = 4.0;
/// The most points to look at in a line.
const MOST: f32 = 512.0;

/// Erases the notes under the mouse.
pub struct EraserTool;

/// What the user erases until they release the mouse.
#[derive(Resource)]
#[resource(id = "notes.eraser")]
struct Erasing {
    /// Where the mouse was in the last frame.
    at: Pos2,
    /// The notes that changed, as they were.
    old: Vec<RedrawNotes>,
}

impl MeshTool for EraserTool {
    fn look(&self) -> MeshToolLook {
        MeshToolLook::new(
            "notes.eraser",
            "Erase the notes",
            Icon::Eraser,
            &sections::MEASURE,
            23,
        )
        .in_family(&families::NOTE)
        .taught_by(lessons::ERASER)
    }

    fn drawn(&self, _: &EditMesh, places: &[Vec3], _: &Projection) -> Option<Drawn> {
        let reached = places.last()?.x;
        let line = lessons::SCRIBBLE.iter().copied().map(Vec3::from);
        let left = line.filter(|place| places.len() < 2 || place.x > reached);
        Some(Drawn::Line(left.collect()))
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Erasing>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) else {
            return ToolStep::Waits;
        };
        if ctx.tool.view.contains_pointer() {
            let line = Line::new(1.5, Color32::WHITE);
            ui.painter().circle_stroke(pointer, RADIUS, line);
        }
        let erasing = ctx.tool.session.remove::<Erasing>();
        let started = || {
            let old = Vec::new();
            ctx.press(ui, false).map(|at| Erasing { at, old })
        };
        let Some(mut erasing) = erasing.or_else(started) else {
            return ToolStep::Waits;
        };
        if ui.input(|input| input.key_pressed(Key::Escape) || input.pointer.secondary_pressed()) {
            for old in &erasing.old {
                redraw(ctx, old);
            }
            return ToolStep::Done;
        }
        erasing.erase(ctx, pointer);
        if ui.input(|input| input.pointer.primary_down()) {
            ctx.tool.session.insert(erasing);
            return ToolStep::Busy;
        }
        ToolStep::Done
    }
}

impl Erasing {
    /// Erases what is between the mouse and where it was.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `pointer` - Where the mouse is.
    fn erase(&mut self, ctx: &mut MeshToolContext, pointer: Pos2) {
        let eraser = Eraser {
            projection: ctx.tool.projection,
            path: [self.at, pointer],
        };
        self.at = pointer;
        let changes = visible(ctx.tool.world, |seen| {
            let strokes = eraser.rest(&seen)?;
            let notes = Some(seen.entity);
            if self.old.iter().all(|old| old.notes != notes) {
                let strokes = seen.notes.strokes.clone();
                self.old.push(RedrawNotes { notes, strokes });
            }
            Some(RedrawNotes { notes, strokes })
        });
        for change in changes.iter().flatten() {
            redraw(ctx, change);
        }
    }
}

/// Changes notes. Everything until the mouse is released is undone together.
///
/// # Arguments
///
/// * `ctx` - Where the user works.
/// * `change` - The notes and their lines.
fn redraw(ctx: &mut MeshToolContext, change: &RedrawNotes) {
    let gesture = Id::unique("notes.eraser");
    ctx.tool.commands.act_during(gesture, change);
}

/// What erases in a frame.
struct Eraser<'a> {
    projection: &'a Projection,
    /// Where the mouse was, and where it is.
    path: [Pos2; 2],
}

impl Eraser<'_> {
    /// What is left of notes, or nothing if they do not change.
    ///
    /// # Arguments
    ///
    /// * `seen` - The notes.
    fn rest(&self, seen: &Seen) -> Option<Vec<Stroke>> {
        let is_erased = |point: &Vec3| {
            let shown = self.on_screen(seen, *point);
            shown.is_some_and(|shown| distance_to_line(shown, self.path) <= RADIUS)
        };
        let steps = |ends: [Vec3; 2]| {
            let [start, end] = ends.map(|end| self.on_screen(seen, end));
            let length = start.zip(end).map(|(start, end)| start.distance(end));
            length.map_or(MOST, |length| (length / STEP).clamp(1.0, MOST).ceil())
        };
        let parts = seen.notes.strokes.iter();
        let parts = parts.map(|stroke| cut(&stroke.points, steps, is_erased));
        let parts: Vec<_> = parts.collect();
        let is_changed = parts.iter().any(Option::is_some);
        let rest = parts.into_iter().zip(&seen.notes.strokes);
        let rest = rest.flat_map(|(parts, old)| parts.unwrap_or_else(|| vec![old.clone()]));
        is_changed.then(|| rest.collect())
    }

    /// Where a point is on the screen. `None` if the user cannot see it.
    ///
    /// # Arguments
    ///
    /// * `seen` - The notes that have it.
    /// * `point` - The point.
    fn on_screen(&self, seen: &Seen, point: Vec3) -> Option<Pos2> {
        self.projection.point(seen.place.transform_point3(point))
    }
}

/// The parts of a line that are left once some of its points are erased, or nothing if it stays whole.
///
/// # Arguments
///
/// * `points` - The points of the line.
/// * `steps` - In how many steps to look between two points.
/// * `is_erased` - Whether a point disappears. Points between those of the line can too.
fn cut(
    points: &[Vec3],
    steps: impl Fn([Vec3; 2]) -> f32,
    is_erased: impl Fn(&Vec3) -> bool,
) -> Option<Vec<Stroke>> {
    let start = points.first().map(|start| (*start, true, is_erased(start)));
    let along = points.windows(2).flat_map(|ends| {
        let ends = [ends[0], ends[1]];
        let count = steps(ends);
        let is_erased = &is_erased;
        (1..=count as u16).map(move |step| {
            let point = ends[0].lerp(ends[1], f32::from(step) / count);
            (point, f32::from(step) == count, is_erased(&point))
        })
    });
    let steps: Vec<_> = start.into_iter().chain(along).collect();
    if !steps.iter().any(|(.., is_erased)| *is_erased) {
        return None;
    }
    let parts = steps.split(|(.., is_erased)| *is_erased);
    let parts = parts.filter(|part| part.len() > 1).map(|part| {
        let last = part.len() - 1;
        let kept = part.iter().enumerate();
        let kept =
            kept.filter(|(index, (_, is_corner, _))| *is_corner || *index == 0 || *index == last);
        Stroke {
            points: kept.map(|(_, (point, ..))| *point).collect(),
        }
    });
    Some(parts.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_cut_where_it_is_erased() {
        let points = [0.0, 1.0, 2.0, 3.0].map(|x| Vec3::new(x, 0.0, 0.0));
        assert_eq!(cut(&points, |_| 16.0, |_| false), None);
        assert_eq!(cut(&points, |_| 16.0, |_| true), Some(Vec::new()));
        let parts = cut(&points, |_| 16.0, |point| (1.2..1.8).contains(&point.x)).unwrap();
        let [start, end] = parts.try_into().unwrap();
        assert_eq!((start.points.len(), end.points.len()), (3, 3));
        assert!(start.points[2].x > 1.1 && start.points[2].x < 1.2);
        assert!(end.points[0].x >= 1.8 && end.points[0].x < 1.9);
        assert_eq!(end.points[1..], points[2..]);
        let parts = cut(&points, |_| 16.0, |point| point.x > 2.5).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].points[..3], points[..3]);
    }
}
