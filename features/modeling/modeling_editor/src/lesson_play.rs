//! Plays the example of a tool: moves a mouse that is not there, and does what the tool would do.

use crate::lesson_example::Example;
use crate::motion::Motion;
use crate::operation_handles::OnEdge;
use crate::own_lessons::{self, Path};
use crate::own_tool::OwnTool;
use edit_mesh_types::EditMesh;
use editor_api::egui::{Pos2, Rect, Ui, Vec2, vec2};
use editor_api::{Lens, Viewpoint};
use engine_api::ecs::{Resource, Value};
use glam::{Affine3A, Vec3};
use modeling_editor_types::{Drawn, Grab, Handle, Lesson};
use scene_editor_types::Projection;
use scene_types::Transform;
use std::sync::Arc;
use std::time::Duration;

/// When the mouse is over the handle, in seconds from the start.
const THERE: f64 = 0.35;
/// When it presses the button.
const PRESSED: f64 = 0.45;
/// When it starts to move again.
const PULLS: f64 = 0.5;
/// When it stops.
const STOPS: f64 = 1.45;
/// When it releases the button.
const RELEASED: f64 = 1.55;
/// When everything starts again.
const END: f64 = 2.3;

/// Where a value is, from the mouse.
const BESIDE: Vec2 = vec2(46.0, 8.0);
/// How far the mouse is when an example starts.
const FROM: Vec2 = vec2(70.0, 45.0);

/// The example that is on the screen. It is in the session.
#[derive(Resource)]
#[resource(id = "modeling_editor.lesson")]
pub struct Play {
    /// The tool that it is for.
    tool: &'static str,
    lesson: Lesson,
    since: f64,
    /// The last one that showed it. It starts again if there was one without it.
    frame: u64,
    cube: Arc<EditMesh>,
    /// The settings that the mouse gave last, and what the operation did with them.
    done: Option<(Value, Arc<EditMesh>)>,
}

/// What an example looks like at some point.
pub struct Frame {
    pub projection: Projection,
    pub mesh: Arc<EditMesh>,
    pub handles: Vec<Handle>,
    /// The number of the handle that is under the mouse.
    pub lit: Option<usize>,
    /// The axes that the movement is held to.
    pub axes: Vec<(usize, [Vec3; 2])>,
    /// The edge that the operation slides along.
    pub on_edge: Option<OnEdge>,
    /// The line that the mouse draws.
    pub drawn: Vec<Vec3>,
    /// Whether the line goes from point to point, instead of along the movement.
    pub has_corners: bool,
    /// What the mouse goes around to select, on the screen.
    pub around: Option<Vec<Pos2>>,
    /// Where the cursor is, for the tool that places it.
    pub cursor: Option<Vec3>,
    pub pointer: Pos2,
    pub is_pressed: bool,
    /// What the mouse gives to the operation, and where to write it.
    pub value: Option<(Pos2, String)>,
}

impl Play {
    /// Goes on with an example, or starts it if another one was there.
    ///
    /// # Arguments
    ///
    /// * `before` - What was there.
    /// * `ui` - Where it is shown.
    /// * `example` - What to show.
    pub fn go_on(before: Option<Self>, ui: &Ui, example: &Example) -> Self {
        let frame = ui.ctx().cumulative_frame_nr();
        let (tool, lesson) = (example.name, example.lesson);
        let is_it = |it: &Self| (it.tool, it.lesson) == (tool, lesson) && it.frame + 1 >= frame;
        let play = before.filter(is_it).unwrap_or_else(|| Self {
            tool,
            lesson,
            since: ui.input(|input| input.time),
            frame,
            cube: Arc::new(lesson.cube()),
            done: None,
        });
        Self { frame, ..play }
    }

    /// What to show now. `None` if the operation cannot be shown.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where it is shown.
    /// * `example` - What to show.
    /// * `area` - Where the picture is.
    pub fn frame(&mut self, ui: &Ui, example: &Example, area: Rect) -> Option<Frame> {
        let time = (ui.input(|input| input.time) - self.since) % END;
        let frame = self.at(time, example, area)?;
        if ui.input(|input| input.focused) {
            ui.request_repaint_after(until_next(time));
        }
        Some(frame)
    }

    /// The same at a given time.
    ///
    /// # Arguments
    ///
    /// * `time` - In seconds from the start.
    /// * `example` - What to show.
    /// * `area` - Where the picture is.
    fn at(&mut self, time: f64, example: &Example, area: Rect) -> Option<Frame> {
        let lesson = example.lesson;
        let projection = Projection::new(&eye(lesson.room), area);
        if let Grab::Line { places, is_dragged } = lesson.grab {
            let places: Vec<_> = places.iter().copied().map(Vec3::from).collect();
            return self.draw(time, example, &projection, &places, is_dragged);
        }
        let held = example.held(&self.cube, &projection)?;
        let grip = projection.point(held.grip)?;
        let pull = Vec2::from(lesson.pull) * part(time, PULLS, STOPS);
        let away = FROM * (1.0 - part(time, 0.0, THERE));
        let motion = Motion::new(held.center, grip + pull).held_by(&held.motion);
        let motion = motion.started_at(grip, &projection);
        let mut frame = self.still(&projection, grip + away + pull);
        frame.is_pressed = (PRESSED..RELEASED).contains(&time);
        if time < PRESSED {
            let is_there = time >= THERE;
            if is_there && held.handle.is_none() {
                frame.mesh = self.result(example, &held.start)?;
            }
            frame.lit = held.handle.filter(|_| is_there);
            if example.shows_handles() {
                frame.handles = held.handles;
            }
            return Some(frame);
        }
        let gesture = motion.gesture(&projection, &Affine3A::IDENTITY, None);
        let settings = example.follow(&held.start, &self.cube, &gesture)?;
        frame.mesh = self.result(example, &settings)?;
        if frame.is_pressed {
            frame.axes = motion.held_axes(&Affine3A::IDENTITY);
            frame.on_edge = example.on_edge(&settings, &self.cube);
            let place = frame.pointer + beside(grip + Vec2::from(lesson.pull), area);
            frame.value = example.value(&settings).map(|value| (place, value));
        } else if held.handle.is_some() && example.shows_handles() {
            (_, frame.handles) = example.handles(&frame.mesh, &projection)?;
        }
        Some(frame)
    }

    /// The cube before the operation, without anything over it but the mouse.
    ///
    /// # Arguments
    ///
    /// * `projection` - How the picture shows it.
    /// * `pointer` - Where the mouse is.
    fn still(&self, projection: &Projection, pointer: Pos2) -> Frame {
        Frame {
            projection: projection.clone(),
            mesh: self.cube.clone(),
            handles: Vec::new(),
            lit: None,
            axes: Vec::new(),
            on_edge: None,
            drawn: Vec::new(),
            has_corners: true,
            around: None,
            cursor: None,
            pointer,
            is_pressed: false,
            value: None,
        }
    }

    /// The same as [`at`](Self::at) for a tool that draws a line.
    ///
    /// # Arguments
    ///
    /// * `time` - In seconds from the start.
    /// * `example` - What to show.
    /// * `projection` - How the picture shows the cube.
    /// * `places` - What the line goes through. There is at least one.
    /// * `is_dragged` - Whether the button stays pressed.
    fn draw(
        &mut self,
        time: f64,
        example: &Example,
        projection: &Projection,
        places: &[Vec3],
        is_dragged: bool,
    ) -> Option<Frame> {
        const CLICK: f32 = 0.12;
        let last = places.len().checked_sub(1)?;
        let progress = part(time, PULLS, STOPS);
        let done = progress * last as f32;
        let before = done as usize;
        let after = (before + 1).min(last);
        let now = places[before].lerp(places[after], done - before as f32);
        let away = FROM * (1.0 - part(time, 0.0, THERE));
        let mut frame = self.still(projection, projection.point(now)? + away);
        if time < PRESSED {
            match example.drawn(&self.cube, &places[..1], projection) {
                Some(Drawn::Mesh(mesh)) => frame.mesh = Arc::new(mesh),
                Some(Drawn::Line(line)) => {
                    frame.has_corners = false;
                    frame.drawn = line;
                }
                _ if example.own == Some(OwnTool::Cursor) => {
                    frame.cursor = Some(own_lessons::FIRST_CURSOR);
                }
                _ => {}
            }
            return Some(frame);
        }
        if let Some(own) = example.own {
            let is_over = time >= RELEASED;
            let path = Path { places, done, now };
            own_lessons::play(own, &path, is_over, &mut frame);
            return Some(frame);
        }
        let line: Vec<_> = places[..=before].iter().copied().chain([now]).collect();
        let is_over = time >= RELEASED;
        match example.drawn(&self.cube, &line, projection) {
            Some(Drawn::Settings(settings)) if is_over => {
                frame.mesh = self.result(example, &settings)?;
                return Some(frame);
            }
            Some(Drawn::Text(text)) => frame.value = Some((frame.pointer + BESIDE, text)),
            Some(Drawn::Mesh(mesh)) => {
                frame.is_pressed = !is_over;
                frame.mesh = Arc::new(mesh);
                return Some(frame);
            }
            Some(Drawn::Line(left)) => {
                frame.is_pressed = !is_over;
                frame.has_corners = false;
                frame.drawn = left;
                return Some(frame);
            }
            _ => {}
        }
        let is_clicked = match last {
            0 => progress > 1.0 - CLICK,
            _ => (done - done.round()).abs() < CLICK,
        };
        frame.is_pressed = !is_over && (is_dragged || is_clicked);
        frame.drawn = line;
        Some(frame)
    }

    /// What the operation does to the cube.
    ///
    /// # Arguments
    ///
    /// * `example` - What to show.
    /// * `settings` - Its settings.
    fn result(&mut self, example: &Example, settings: &Value) -> Option<Arc<EditMesh>> {
        let done = self.done.as_ref().filter(|(of, _)| of == settings);
        if let Some((_, mesh)) = done {
            return Some(mesh.clone());
        }
        let mesh = example.apply(settings, &self.cube)?;
        self.done = Some((settings.clone(), mesh.clone()));
        Some(mesh)
    }
}

/// Where to write a value, from the mouse. It is always on the same side, the one that has room at the end.
///
/// # Arguments
///
/// * `end` - Where the mouse stops.
/// * `area` - Where the picture is.
fn beside(end: Pos2, area: Rect) -> Vec2 {
    const LONGEST: f32 = 85.0;
    match end.x + LONGEST < area.right() {
        true => BESIDE,
        false => vec2(-BESIDE.x, BESIDE.y),
    }
}

/// Where the example is seen from.
///
/// # Arguments
///
/// * `room` - How much room to leave above the cube, in meters.
pub fn eye(room: f32) -> Viewpoint {
    const FROM: Vec3 = Vec3::new(2.6, 2.3, 4.4);
    /// How high the cube looks from there, in meters.
    const CUBE: f32 = 1.85;
    let target = Vec3::Y * room / 2.0;
    let half = (CUBE + room) / 2.0;
    Viewpoint {
        place: Transform::at(FROM + target).looking_at(target).affine(),
        lens: Lens::Perspective {
            field_of_view: 2.0 * (half / FROM.length()).atan(),
        },
        near: 0.1,
    }
}

/// How long the picture stays the same. Nothing is drawn meanwhile, and neither is the scene.
///
/// # Arguments
///
/// * `time` - Now, in seconds from the start.
fn until_next(time: f64) -> Duration {
    const PERIOD: Duration = Duration::from_millis(33);
    if (0.0..THERE).contains(&time) || (PULLS..STOPS).contains(&time) {
        return PERIOD;
    }
    let mut changes = [PRESSED, PULLS, RELEASED, END].into_iter();
    let next = changes.find(|change| *change > time).unwrap_or(END);
    Duration::from_secs_f64(next - time).max(PERIOD)
}

/// How much of a movement is done, from 0 to 1. It starts and ends slowly.
///
/// # Arguments
///
/// * `time` - Now.
/// * `start` - When it starts.
/// * `end` - When it ends.
pub fn part(time: f64, start: f64, end: f64) -> f32 {
    let done = ((time - start) / (end - start)).clamp(0.0, 1.0) as f32;
    done * done * (3.0 - 2.0 * done)
}
