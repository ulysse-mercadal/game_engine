use crate::lessons;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Pos2, Ui, Vec2};
use editor_api::ui_kit::{Icon, tr};
use engine_api::ResourceMap;
use engine_api::ecs::Resource;
use glam::{Affine3A, Vec3};
use modeling_editor_types::{
    Aimed, Drawn, MeshInView, MeshTool, MeshToolContext, MeshToolLook, Operate, Sketch,
    ToolChoices, ToolStep, WorkOn, sections,
};
use scene_editor_types::{Projection, ToolContext};
use serde_json::{Value, json};
use std::sync::Arc;

const ID: &str = "cut_tools.knife";
const OPERATION: &str = "mesh.knife";
/// The setting that a key changes for a single cut.
const CUTS_THROUGH: &str = "cuts_through";

/// Cuts the faces along lines that the user draws point by point.
pub struct KnifeTool;

/// What the user drew. Points are in the mesh.
#[derive(Resource, Default)]
#[resource(id = "cut_tools.knife")]
struct Lines {
    /// The mesh that they drew on. The lines are lost if it changes meanwhile.
    mesh: Arc<EditMesh>,
    /// The last one goes on.
    lines: Vec<Vec<Vec3>>,
    /// Starts as the user chose for every cut.
    cuts_through: bool,
    /// Lines only go in some directions on the screen.
    keeps_angles: bool,
}

impl MeshTool for KnifeTool {
    fn look(&self) -> MeshToolLook {
        MeshToolLook::new(ID, "Knife", Icon::Knife, &sections::CUT, 30)
            .does(OPERATION, &["lines", "eye", "direction"])
            .shortcut(KeyboardShortcut::new(Modifiers::NONE, Key::K))
            .only_on(WorkOn::Mesh)
            .taught_by(lessons::KNIFE)
    }

    fn drawn(&self, _: &EditMesh, places: &[Vec3], projection: &Projection) -> Option<Drawn> {
        let lines = [places.to_vec()];
        let settings = settings(&lines, &Affine3A::IDENTITY, projection);
        Some(Drawn::Settings(settings))
    }

    fn leave(&self, session: &mut ResourceMap) {
        session.remove::<Lines>();
    }

    fn ui(&self, ui: &mut Ui, ctx: &mut MeshToolContext) -> ToolStep {
        let Some(edited) = ctx.edited.clone() else {
            return ToolStep::Done;
        };
        let drawn = ctx.tool.session.remove::<Lines>();
        let drawn = drawn.filter(|drawn| Arc::ptr_eq(&drawn.mesh, &edited.mesh));
        let mut drawn = drawn.unwrap_or_else(|| Lines {
            mesh: edited.mesh.clone(),
            ..Lines::default()
        });
        let was_busy = drawn.is_started();
        if !was_busy {
            let choices = ctx.tool.session.get_or_default::<ToolChoices>();
            drawn.cuts_through = choices.is_on(ID, CUTS_THROUGH);
        }
        let end = drawn.follow_keys(ui);
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let aimed = pointer.and_then(|pointer| drawn.aim(ui, ctx.tool, &edited, pointer));
        if let Some((aimed, pressed)) = aimed.zip(ctx.press(ui, was_busy)) {
            let is_closed = drawn.ends_at(ctx.tool, &edited, pressed);
            drawn.add(aimed.place, is_closed);
        }
        drawn.show(ui, ctx.tool, &edited, aimed);
        ctx.hint(ui, &drawn.title(), help());
        match end {
            Some(End::Accept) if was_busy => {
                let action = drawn.cut(ctx.tool, &edited);
                ctx.tool.commands.act(&action);
                ToolStep::Done
            }
            Some(End::Cancel) if was_busy => ToolStep::Done,
            _ => {
                let is_started = drawn.is_started();
                ctx.tool.session.insert(drawn);
                if is_started {
                    ToolStep::Busy
                } else {
                    ToolStep::Waits
                }
            }
        }
    }
}

/// How the user ends their drawing.
enum End {
    Accept,
    Cancel,
}

/// The keys and the buttons that the user can use.
fn help() -> &'static str {
    tr(
        "Click to add points, twice to close. Enter cuts, right click starts another line. Shift: middles, \
         Ctrl: anywhere, C: angles, Z: through.",
    )
}

impl Lines {
    /// Whether there is a point.
    fn is_started(&self) -> bool {
        self.lines.iter().any(|line| !line.is_empty())
    }

    /// What the user reads for the tool, with its settings.
    fn title(&self) -> String {
        let mut title = tr("Knife").to_owned();
        let settings = [
            (self.cuts_through, "Cut through the mesh"),
            (self.keeps_angles, "Keep angles"),
        ];
        for (_, name) in settings.into_iter().filter(|(is_on, _)| *is_on) {
            title = format!("{title}  {}", tr(name));
        }
        title
    }

    /// Reads the keys and the right button of the mouse. Returns how the drawing ends, if it does.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    fn follow_keys(&mut self, ui: &Ui) -> Option<End> {
        if !self.is_started() {
            return None;
        }
        ui.input(|input| {
            let is_pressed = |key| input.modifiers.is_none() && input.key_pressed(key);
            self.cuts_through ^= is_pressed(Key::Z);
            self.keeps_angles ^= is_pressed(Key::C);
            if input.pointer.secondary_pressed() || input.key_pressed(Key::E) {
                self.lines.push(Vec::new());
            }
            let is_accepted = [Key::Enter, Key::Space].into_iter();
            let is_accepted = is_accepted.into_iter().any(|key| input.key_pressed(key));
            match input.key_pressed(Key::Escape) {
                true => Some(End::Cancel),
                false => is_accepted.then_some(End::Accept),
            }
        })
    }

    /// Whether the last point of the line is at a place of the screen.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `edited` - The mesh.
    /// * `pointer` - The place.
    fn ends_at(&self, ctx: &ToolContext, edited: &MeshInView, pointer: Pos2) -> bool {
        const CLOSE: f32 = 4.0;
        let last = self.lines.last().and_then(|line| line.last());
        let last = last.and_then(|last| edited.on_screen(ctx, *last));
        last.is_some_and(|last| last.distance(pointer) <= CLOSE)
    }

    /// The point that the user means.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - Where the user works.
    /// * `edited` - The mesh.
    /// * `pointer` - Where the mouse is.
    fn aim(&self, ui: &Ui, ctx: &ToolContext, edited: &MeshInView, pointer: Pos2) -> Option<Aimed> {
        let modifiers = ui.input(|input| input.modifiers);
        let last = self.lines.last().and_then(|line| line.last());
        let last = last.and_then(|last| edited.on_screen(ctx, *last));
        let held = last.filter(|_| self.keeps_angles);
        let pointer = held.map_or(pointer, |last| at_angle(last, pointer));
        if modifiers.command || held.is_some() {
            return edited.under(ctx, pointer);
        }
        let start = self.lines.last().and_then(|line| line.first());
        let is_near = |start: &&Vec3| {
            let start = edited.on_screen(ctx, **start);
            start.is_some_and(|start| start.distance(pointer) <= MeshInView::REACH)
        };
        match start.filter(is_near) {
            Some(start) => Some(Aimed {
                place: *start,
                on: Some(Domain::Vertex),
            }),
            None => edited.aim(ctx, pointer, modifiers.shift),
        }
    }

    /// Adds a point to the last line.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
    /// * `is_closed` - Goes back to the start of the line instead, and starts another one.
    fn add(&mut self, place: Vec3, is_closed: bool) {
        if self.lines.is_empty() {
            self.lines.push(Vec::new());
        }
        let Some(line) = self.lines.last_mut() else {
            return;
        };
        let first = line.first().copied();
        if line.last() != Some(&place) && !is_closed {
            line.push(place);
        }
        let first = first.filter(|first| line.len() > 2 && (is_closed || *first == place));
        if let Some(first) = first {
            if line.last() != Some(&first) {
                line.push(first);
            }
            self.lines.push(Vec::new());
        }
    }

    /// Draws the lines, the one that follows the mouse, and the point that it is on.
    ///
    /// # Arguments
    ///
    /// * `ui` - The view.
    /// * `ctx` - Where the user works.
    /// * `edited` - The mesh.
    /// * `aimed` - The point.
    fn show(&self, ui: &Ui, ctx: &ToolContext, edited: &MeshInView, aimed: Option<Aimed>) {
        let sketch = Sketch::new(ui, ctx, Sketch::DRAWN);
        let in_world = |place: &Vec3| edited.place.transform_point3(*place);
        for line in &self.lines {
            let points: Vec<_> = line.iter().map(in_world).collect();
            sketch.path(&points);
            points.iter().for_each(|point| sketch.dot(*point, 2.5));
        }
        let Some(aimed) = aimed else {
            return;
        };
        let place = in_world(&aimed.place);
        if let Some(last) = self.lines.last().and_then(|line| line.last()) {
            sketch.line([in_world(last), place]);
        }
        let is_held = matches!(aimed.on, Some(Domain::Vertex | Domain::Edge));
        let color = if is_held {
            Sketch::DRAWN
        } else {
            Sketch::STILL
        };
        Sketch::new(ui, ctx, color).dot(place, if is_held { 4.0 } else { 2.5 });
    }

    /// What cuts along the lines.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where the user works.
    /// * `edited` - The mesh.
    fn cut(&self, ctx: &mut ToolContext, edited: &MeshInView) -> Operate {
        let mut settings = settings(&self.lines, &edited.place, ctx.projection);
        let choices = ctx.session.get_or_default::<ToolChoices>();
        choices.fill(ID, &mut settings);
        settings[CUTS_THROUGH] = self.cuts_through.into();
        edited.operate(OPERATION, settings)
    }
}

/// The settings that cut along lines, as the user sees them.
///
/// # Arguments
///
/// * `lines` - The lines, in the mesh.
/// * `place` - Where the object of the mesh is.
/// * `projection` - How the view shows the world.
fn settings(lines: &[Vec<Vec3>], place: &Affine3A, projection: &Projection) -> Value {
    let to_mesh = place.inverse();
    let lines = lines.iter().filter(|line| line.len() > 1);
    let lines: Vec<_> = lines.map(|line| json!({ "points": line })).collect();
    let eye = projection.eye_place();
    json!({
        "lines": lines,
        "eye": eye.map(|eye| to_mesh.transform_point3(eye)),
        "direction": to_mesh.transform_vector3(projection.forward()),
    })
}

/// The closest place to the mouse that is at one of the angles that the user can keep.
///
/// # Arguments
///
/// * `from` - Where the line starts.
/// * `pointer` - Where the mouse is.
fn at_angle(from: Pos2, pointer: Pos2) -> Pos2 {
    const STEP: f32 = std::f32::consts::PI / 6.0;
    let way = pointer - from;
    let direction = Vec2::angled((way.angle() / STEP).round() * STEP);
    from + direction * way.dot(direction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor_api::egui::pos2;

    #[test]
    fn a_line_closes_on_its_first_point() {
        let mut drawn = Lines::default();
        for place in [Vec3::ZERO, Vec3::X, Vec3::X, Vec3::Y, Vec3::ZERO] {
            drawn.add(place, false);
        }
        assert_eq!(drawn.lines[0], [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::ZERO]);
        drawn.add(Vec3::Z, false);
        assert_eq!(drawn.lines[1], [Vec3::Z]);
        for place in [Vec3::X, Vec3::Y] {
            drawn.add(place, false);
        }
        drawn.add(Vec3::Y, true);
        assert_eq!(drawn.lines[1], [Vec3::Z, Vec3::X, Vec3::Y, Vec3::Z]);
        assert_eq!(drawn.lines.len(), 3);
    }

    #[test]
    fn a_line_keeps_an_angle() {
        let held = at_angle(pos2(10.0, 10.0), pos2(20.0, 11.0));
        assert!(held.distance(pos2(20.0, 10.0)) < 1e-4);
    }
}
