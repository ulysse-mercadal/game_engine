//! Plays the example of a tool: moves a mouse that is not there, and does what the tool would do.

use crate::motion::Motion;
use crate::operation_handles::{Anchor, Around, OnEdge, Seen, handles, on_edge, value};
use crate::operations::{Choice, apply, axes_of_view, follow, set};
use edit_mesh_types::EditMesh;
use editor_api::egui::{Pos2, Rect, Ui, Vec2, vec2};
use editor_api::{Lens, Viewpoint, WorldView};
use engine_api::ecs::{Resource, Value};
use glam::{Affine3A, Vec3};
use modeling_editor_types::{Given, Grab, Handle, Lesson, StartMotion, Target};
use scene_editor_types::Projection;
use scene_types::Transform;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

/// When the mouse is over the handle, in seconds from the start.
const THERE: f64 = 0.8;
/// When it presses the button.
const PRESSED: f64 = 1.1;
/// When it starts to move again.
const PULLS: f64 = 1.3;
/// When it stops.
const STOPS: f64 = 2.6;
/// When it releases the button.
const RELEASED: f64 = 2.9;
/// When everything starts again.
const END: f64 = 4.2;

/// The example that is on the screen. It is in the session.
#[derive(Resource)]
#[resource(id = "modeling_editor.lesson")]
pub struct Play {
    /// The operation that it is for.
    operation: &'static str,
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
    /// * `choice` - The operation.
    /// * `lesson` - What to show of it.
    pub fn go_on(before: Option<Self>, ui: &Ui, choice: &Choice, lesson: Lesson) -> Self {
        let frame = ui.ctx().cumulative_frame_nr();
        let operation = choice.look.id();
        let is_it =
            |it: &Self| (it.operation, it.lesson) == (operation, lesson) && it.frame + 1 >= frame;
        let play = before.filter(is_it).unwrap_or_else(|| Self {
            operation,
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
    /// * `world` - The scene, which has the operations.
    /// * `choice` - The operation.
    /// * `lesson` - What to show of it.
    /// * `area` - Where the picture is.
    pub fn frame(
        &mut self,
        ui: &Ui,
        world: WorldView,
        choice: &Choice,
        lesson: Lesson,
        area: Rect,
    ) -> Option<Frame> {
        let time = (ui.input(|input| input.time) - self.since) % END;
        let frame = self.at(time, world, choice, lesson, area)?;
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
    /// * `world` - The scene, which has the operations.
    /// * `choice` - The operation.
    /// * `lesson` - What to show of it.
    /// * `area` - Where the picture is.
    fn at(
        &mut self,
        time: f64,
        world: WorldView,
        choice: &Choice,
        lesson: Lesson,
        area: Rect,
    ) -> Option<Frame> {
        const FROM: Vec2 = vec2(70.0, 45.0);
        let projection = Projection::new(&eye(lesson.room), area);
        let start = first_settings(world, choice, &projection)?;
        let held = Held::of(&self.cube, choice, lesson, start, &projection)?;
        let grip = projection.point(held.grip)?;
        let pull = Vec2::from(lesson.pull) * part(time, PULLS, STOPS);
        let away = FROM * (1.0 - part(time, 0.0, THERE));
        let motion = Motion::new(held.center, grip + pull).held_by(&held.motion);
        let motion = motion.started_at(grip, &projection);
        let mut frame = Frame {
            mesh: self.cube.clone(),
            handles: Vec::new(),
            lit: None,
            axes: Vec::new(),
            on_edge: None,
            pointer: grip + away + pull,
            is_pressed: (PRESSED..RELEASED).contains(&time),
            value: None,
            projection: projection.clone(),
        };
        if time < PRESSED {
            let is_there = time >= THERE;
            if is_there && held.handle.is_none() {
                frame.mesh = self.result(world, choice, &held.start)?;
            }
            frame.lit = held.handle.filter(|_| is_there);
            frame.handles = held.handles;
            return Some(frame);
        }
        let gesture = motion.gesture(&projection, &Affine3A::IDENTITY, None);
        let settings = follow(world, choice.look.id(), &held.start, &self.cube, &gesture).ok()?;
        frame.mesh = self.result(world, choice, &settings)?;
        if frame.is_pressed {
            frame.axes = motion.held_axes(&Affine3A::IDENTITY);
            frame.on_edge = on_edge(choice, &settings, &self.cube, &Affine3A::IDENTITY);
            let place = frame.pointer + beside(grip + Vec2::from(lesson.pull), area);
            frame.value = value(choice, &settings).map(|value| (place, value));
        } else if held.handle.is_some() {
            (_, frame.handles) = handles_on(&frame.mesh, choice, &projection)?;
        }
        Some(frame)
    }

    /// What the operation does to the cube.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, which has the operations.
    /// * `choice` - The operation.
    /// * `settings` - Its settings.
    fn result(
        &mut self,
        world: WorldView,
        choice: &Choice,
        settings: &Value,
    ) -> Option<Arc<EditMesh>> {
        let done = self.done.as_ref().filter(|(of, _)| of == settings);
        if let Some((_, mesh)) = done {
            return Some(mesh.clone());
        }
        let mesh = apply(world, choice.look.id(), settings, &self.cube).ok()?;
        self.done = Some((settings.clone(), mesh.clone()));
        Some(mesh)
    }
}

/// What the mouse pulls in an example.
struct Held {
    /// The settings before the mouse moves.
    start: Value,
    /// The point that the operation is around.
    center: Vec3,
    /// Where the mouse presses.
    grip: Vec3,
    motion: StartMotion,
    /// Every handle of the operation.
    handles: Vec<Handle>,
    /// The number of the one that is pulled. `None` if it is an edge of the mesh.
    handle: Option<usize>,
}

impl Held {
    /// What the mouse pulls. `None` if it is not there.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh before the operation.
    /// * `choice` - The operation.
    /// * `lesson` - What to show of it.
    /// * `start` - The settings that the operation starts with.
    /// * `projection` - How the picture shows the mesh.
    fn of(
        mesh: &EditMesh,
        choice: &Choice,
        lesson: Lesson,
        start: Value,
        projection: &Projection,
    ) -> Option<Self> {
        if let Grab::Edge(place) = lesson.grab {
            return Self::edge(mesh, choice, start, Vec3::from(place));
        }
        let (center, handles) = handles_on(mesh, choice, projection)?;
        let handle = handles.iter().position(|handle| lesson.grab.is(handle))?;
        Some(Self {
            start,
            center,
            grip: handles[handle].grip(),
            motion: handles[handle].motion,
            handles,
            handle: Some(handle),
        })
    }

    /// An edge of the mesh. `None` if there is none, or if the operation takes none.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh before the operation.
    /// * `choice` - The operation.
    /// * `start` - The settings that the operation starts with.
    /// * `place` - The middle of the edge.
    fn edge(mesh: &EditMesh, choice: &Choice, mut start: Value, place: Vec3) -> Option<Self> {
        const CLOSE: f32 = 1e-4;
        let Some(Target::Edge(setting)) = choice.entry.target else {
            return None;
        };
        let edge = mesh.edges().iter().position(|ends| {
            let [a, b] = ends.map(|end| mesh.position(end));
            a.midpoint(b).distance(place) < CLOSE
        });
        set(&mut start, setting, edge?.into());
        Some(Self {
            start,
            center: place,
            grip: place,
            motion: StartMotion {
                operation: choice.look.id(),
                center: None,
                limit: None,
                is_straight: false,
            },
            handles: Vec::new(),
            handle: None,
        })
    }
}

/// The settings that an operation starts with in an example. `None` if its plugin is gone.
///
/// # Arguments
///
/// * `world` - The scene, which has the operations.
/// * `choice` - The operation.
/// * `projection` - How the picture shows the mesh.
fn first_settings(world: WorldView, choice: &Choice, projection: &Projection) -> Option<Value> {
    let mut settings = choice.settings(world, None)?;
    for (name, given) in &choice.entry.given {
        if *given == Given::View {
            let axes = axes_of_view(projection, &Affine3A::IDENTITY);
            set(&mut settings, name, json!(axes));
        }
    }
    Some(settings)
}

/// The handles of an operation on a mesh, and the point that they are around.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `choice` - The operation.
/// * `projection` - How the picture shows it.
fn handles_on(
    mesh: &EditMesh,
    choice: &Choice,
    projection: &Projection,
) -> Option<(Vec3, Vec<Handle>)> {
    const SIZE: f32 = 0.5;
    let kind = choice.entry.handle?;
    let anchor = Anchor::of(mesh, Around::Selection, kind)?;
    let seen = Seen {
        projection,
        is_local: false,
        size: SIZE,
    };
    let handles = handles(seen, kind, &Affine3A::IDENTITY, &anchor);
    Some((anchor.center(), handles))
}

/// Where to write a value, from the mouse. It is always on the same side, the one that has room at the end.
///
/// # Arguments
///
/// * `end` - Where the mouse stops.
/// * `area` - Where the picture is.
fn beside(end: Pos2, area: Rect) -> Vec2 {
    const RIGHT: Vec2 = vec2(46.0, 8.0);
    const LONGEST: f32 = 85.0;
    match end.x + LONGEST < area.right() {
        true => RIGHT,
        false => vec2(-RIGHT.x, RIGHT.y),
    }
}

/// Where the example is seen from.
///
/// # Arguments
///
/// * `room` - How much room to leave above the cube, in meters.
fn eye(room: f32) -> Viewpoint {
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
fn part(time: f64, start: f64, end: f64) -> f32 {
    let done = ((time - start) / (end - start)).clamp(0.0, 1.0) as f32;
    done * done * (3.0 - 2.0 * done)
}
