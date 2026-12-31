//! The examples of the tools that the workspace has by itself.

use crate::lesson_play::Frame;
use crate::own_tool::OwnTool;
use crate::pick::{closest, is_around};
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Key, Pos2, Rect, Vec2};
use editor_api::ui_kit::{KeyHelp, KeyPart};
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_editor_types::{Grab, Lesson};
use scene_editor_types::Projection;
use std::f32::consts::TAU;
use std::sync::Arc;

/// How large the circle that selects is in its example, in points.
const BRUSH: f32 = 15.0;

/// Where the cursor is before the user places it.
pub const FIRST_CURSOR: Vec3 = Vec3::new(-0.5, -0.1, 0.5);

/// The movement of the mouse in an example.
pub struct Path<'a> {
    pub places: &'a [Vec3],
    /// How many of the places it went through, and the part of the way to the next one.
    pub done: f32,
    /// Where it is.
    pub now: Vec3,
}

const ADDS: KeyHelp = KeyHelp {
    keys: &[KeyPart::Shift],
    effect: "Adds to the selection",
};
const REMOVES: KeyHelp = KeyHelp {
    keys: &[KeyPart::Command],
    effect: "Removes from the selection",
};

/// What every example of a selection has.
const SELECTS: Lesson = Lesson {
    pieces: 5,
    chosen: Lesson::NOTHING,
    room: 0.0,
    keys: &[ADDS, REMOVES],
    ..Lesson::PLAIN
};

/// The example of a tool of the workspace.
///
/// # Arguments
///
/// * `tool` - The tool.
pub fn lesson(tool: OwnTool) -> Lesson {
    match tool {
        OwnTool::Select => SELECT_BOX,
        OwnTool::Grab => GRAB,
        OwnTool::Circle => CIRCLE,
        OwnTool::Lasso => LASSO,
        OwnTool::Cursor => CURSOR,
    }
}

/// The example of the tool that selects objects.
pub const CLICK: Lesson = Lesson {
    grab: Grab::Line {
        places: &[[-0.2, 0.0, 0.5], [0.2, 0.2, 0.5]],
        is_dragged: false,
    },
    purpose: "Selects what is under the mouse",
    keys: &[ADDS],
    ..SELECTS
};

const GRAB: Lesson = Lesson {
    purpose: "Selects what is under the mouse, or moves it",
    ..CLICK
};

const SELECT_BOX: Lesson = Lesson {
    grab: Grab::Line {
        places: &[[-0.45, 0.45, 0.5], [0.3, -0.25, 0.5]],
        is_dragged: true,
    },
    purpose: "Selects all that is in a box",
    ..SELECTS
};

const CIRCLE: Lesson = Lesson {
    grab: Grab::Line {
        places: &[
            [-0.4, 0.3, 0.5],
            [-0.1, -0.1, 0.5],
            [0.2, -0.1, 0.5],
            [0.4, 0.3, 0.5],
        ],
        is_dragged: true,
    },
    purpose: "Paints the selection with a circle",
    keys: &[Lesson::wheel("Changes the size"), ADDS, REMOVES],
    ..SELECTS
};

const LASSO: Lesson = Lesson {
    grab: Grab::Line {
        places: &[
            [-0.3, 0.4, 0.5],
            [-0.45, 0.1, 0.5],
            [-0.3, -0.3, 0.5],
            [0.1, -0.4, 0.5],
            [0.4, -0.1, 0.5],
            [0.3, 0.3, 0.5],
            [0.0, 0.45, 0.5],
        ],
        is_dragged: true,
    },
    purpose: "Selects all that you draw around",
    ..SELECTS
};

const CURSOR: Lesson = Lesson {
    chosen: Lesson::NOTHING,
    grab: Grab::Line {
        places: &[[0.2, 0.5, 0.1]],
        is_dragged: false,
    },
    purpose: "Places the point where things are added and turned around",
    keys: &[KeyHelp {
        keys: &[KeyPart::Shift, KeyPart::Key(Key::S)],
        effect: "Puts it on the selection",
    }],
    ..Lesson::PLAIN
};

/// What a tool does at some point of its example.
///
/// # Arguments
///
/// * `tool` - The tool.
/// * `path` - Where the mouse went.
/// * `is_over` - Whether the mouse was released.
/// * `frame` - Gets what is shown.
pub fn play(tool: OwnTool, path: &Path, is_over: bool, frame: &mut Frame) {
    const CLICK: f32 = 0.12;
    let projection = frame.projection.clone();
    let on_screen = |place: Vec3| projection.point(place).unwrap_or_default();
    let reached = path.done as usize;
    let steps = path.places[..=reached].iter().copied().chain([path.now]);
    let line: Vec<_> = steps.map(on_screen).collect();
    match tool {
        OwnTool::Grab => {
            let aimed = on_screen(path.places[reached]);
            let area = Rect::from_center_size(aimed, Vec2::ZERO);
            frame.is_pressed = (path.done - path.done.round()).abs() < CLICK && !is_over;
            let closest = middles(&frame.mesh, &projection)
                .min_by(|(_, a), (_, b)| {
                    let far = |place: &Pos2| place.distance(area.center());
                    far(a).total_cmp(&far(b))
                })
                .map(|(face, _)| face);
            frame.mesh = chosen(&frame.mesh, |face, _| Some(face) == closest, &projection);
        }
        OwnTool::Select => {
            let area = Rect::from_two_pos(line[0], on_screen(path.now));
            frame.is_pressed = !is_over;
            if is_over {
                frame.mesh = chosen(&frame.mesh, |_, at| area.contains(at), &projection);
            } else {
                let corners = [
                    area.left_top(),
                    area.right_top(),
                    area.right_bottom(),
                    area.left_bottom(),
                ];
                frame.around = Some(corners.to_vec());
            }
        }
        OwnTool::Circle => {
            const SIDES: u32 = 24;
            let is_in = |_, at: Pos2| {
                let mut parts = line.windows(2);
                parts.any(|ends| closest([ends[0], ends[1]], at) < BRUSH)
            };
            frame.mesh = chosen(&frame.mesh, is_in, &projection);
            frame.is_pressed = !is_over;
            let turns = (0..SIDES).map(|side| side as f32 / SIDES as f32 * TAU);
            let center = on_screen(path.now);
            let around = turns.map(|turn| center + Vec2::angled(turn) * BRUSH);
            frame.around = (!is_over).then(|| around.collect());
        }
        OwnTool::Lasso => {
            frame.is_pressed = !is_over;
            if is_over {
                frame.mesh = chosen(&frame.mesh, |_, at| is_around(&line, at), &projection);
            } else {
                frame.around = Some(line);
            }
        }
        OwnTool::Cursor => {
            frame.is_pressed = !is_over && path.done > 0.0;
            frame.cursor = Some(if is_over { path.now } else { FIRST_CURSOR });
        }
    }
}

/// The faces that the user sees, with their middles on the screen.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `projection` - How the picture shows it.
fn middles(mesh: &EditMesh, projection: &Projection) -> impl Iterator<Item = (u32, Pos2)> {
    let forward = projection.forward();
    let faces = 0..mesh.count(Domain::Face) as u32;
    let seen = faces.filter(move |face| mesh.face_normal(*face).dot(forward) < 0.0);
    seen.filter_map(move |face| {
        let corners = mesh.face(face);
        let sum: Vec3 = corners.vertices().map(|it| mesh.position(it)).sum();
        Some((face, projection.point(sum / corners.len() as f32)?))
    })
}

/// The mesh with other faces selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `is_chosen` - Whether a face is selected, from its number and its middle on the screen.
/// * `projection` - How the picture shows it.
fn chosen(
    mesh: &EditMesh,
    is_chosen: impl Fn(u32, Pos2) -> bool,
    projection: &Projection,
) -> Arc<EditMesh> {
    let found = middles(mesh, projection).filter(|(face, middle)| is_chosen(*face, *middle));
    let found: Vec<_> = found.map(|(face, _)| face).collect();
    let mut new = mesh.clone();
    Selection::of_faces(mesh, |face| found.contains(&face)).write(&mut new);
    Arc::new(new)
}
