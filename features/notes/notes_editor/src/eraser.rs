use crate::actions::RedrawNotes;
use crate::marks::{Seen, visible};
use editor_api::egui::{Color32, Id, Pos2, Stroke as Line, Ui};
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use glam::Vec3;
use modeling_editor_types::{MeshTool, MeshToolContext, MeshToolLook, ToolStep};
use notes_types::Stroke;
use scene_editor_types::Projection;

/// How far from the mouse notes disappear, in points of the screen.
const RADIUS: f32 = 12.0;

/// Erases the notes under the mouse.
pub struct EraserTool;

/// Where the mouse was in the last frame, while the user erases.
#[derive(Resource)]
#[resource(id = "notes.eraser")]
struct Before(Pos2);

impl MeshTool for EraserTool {
    fn look(&self) -> MeshToolLook {
        MeshToolLook::new("notes.eraser", "Erase the notes", Icon::Eraser, 413)
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Before>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let help = tr("Drag over the notes to erase them.");
        ctx.hint(ui, tr("Erase the notes"), help);
        let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) else {
            return ToolStep::Waits;
        };
        if ctx.tool.view.contains_pointer() {
            let line = Line::new(1.5, Color32::WHITE);
            ui.painter().circle_stroke(pointer, RADIUS, line);
        }
        let before = ctx.tool.session.remove::<Before>();
        let before = before.map(|Before(before)| before);
        let Some(start) = before.or(ctx.press(ui, false)) else {
            return ToolStep::Waits;
        };
        let eraser = Eraser {
            projection: ctx.tool.projection,
            path: [start, pointer],
        };
        for seen in visible(ctx.tool.world) {
            if let Some(strokes) = eraser.rest(&seen) {
                let notes = Some(seen.entity);
                let action = RedrawNotes { notes, strokes };
                ctx.tool
                    .commands
                    .act_during(Id::new("notes.eraser"), &action);
            }
        }
        if ui.input(|input| input.pointer.primary_down()) {
            ctx.tool.session.insert(Before(pointer));
            return ToolStep::Busy;
        }
        ToolStep::Done
    }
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
            let point = seen.place.transform_point3(*point);
            let shown = self.projection.point(point);
            shown.is_some_and(|shown| self.reaches(shown))
        };
        let parts = seen.notes.strokes.iter();
        let parts = parts.map(|stroke| cut(&stroke.points, is_erased));
        let parts: Vec<_> = parts.collect();
        let is_changed = parts.iter().any(Option::is_some);
        let rest = parts.into_iter().zip(&seen.notes.strokes);
        let rest = rest.flat_map(|(parts, old)| parts.unwrap_or_else(|| vec![old.clone()]));
        is_changed.then(|| rest.collect())
    }

    /// Whether a place of the screen is erased.
    ///
    /// # Arguments
    ///
    /// * `place` - The place.
    fn reaches(&self, place: Pos2) -> bool {
        let [start, end] = self.path;
        let along = end - start;
        let share = (place - start).dot(along) / along.length_sq().max(f32::EPSILON);
        place.distance(start + along * share.clamp(0.0, 1.0)) <= RADIUS
    }
}

/// The parts of a line that are left once some of its points are erased, or nothing if it stays whole.
///
/// # Arguments
///
/// * `points` - The points of the line.
/// * `is_erased` - Whether a point disappears. Points between those of the line can too.
fn cut(points: &[Vec3], is_erased: impl Fn(&Vec3) -> bool) -> Option<Vec<Stroke>> {
    const STEPS: u16 = 16;
    let start = points.first().map(|start| (*start, true, is_erased(start)));
    let along = points.windows(2).flat_map(|ends| {
        let steps = (1..=STEPS).map(|step| {
            let point = ends[0].lerp(ends[1], f32::from(step) / f32::from(STEPS));
            (point, step == STEPS)
        });
        steps.map(|(point, is_corner)| (point, is_corner, is_erased(&point)))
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
        assert_eq!(cut(&points, |_| false), None);
        assert_eq!(cut(&points, |_| true), Some(Vec::new()));
        let parts = cut(&points, |point| (1.2..1.8).contains(&point.x)).unwrap();
        let [start, end] = parts.try_into().unwrap();
        assert_eq!((start.points.len(), end.points.len()), (3, 3));
        assert!(start.points[2].x > 1.1 && start.points[2].x < 1.2);
        assert!(end.points[0].x >= 1.8 && end.points[0].x < 1.9);
        assert_eq!(end.points[1..], points[2..]);
        let parts = cut(&points, |point| point.x > 2.5).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].points[..3], points[..3]);
    }
}
