//! The examples that show how to use the operations that are tools.

use edit_mesh_types::Domain;
use modeling_editor_types::{Grab, Lesson};

/// The front edge of the top of the cube.
const RIDGE: [[f32; 3]; 2] = [[-0.5, 0.5, 0.5], [0.5; 3]];
/// What is around the cube at half of its height.
const BELT: [[f32; 3]; 2] = [[-0.5, 0.0, -0.5], [0.5, 0.0, 0.5]];
/// The middle of the top of the cube.
const SUMMIT: [[f32; 3]; 2] = [[0.0, 0.5, 0.0]; 2];
/// The corner of the cube that is the closest to the user.
const CORNER: [[f32; 3]; 2] = [[0.5; 3]; 2];
/// What cuts the top of the cube in two, from the left to the right.
const PARTING: [[f32; 3]; 2] = [[-0.5, 0.5, 0.0], [0.5, 0.5, 0.0]];

pub const EXTRUDE: Lesson = Lesson {
    chosen: Lesson::TOP,
    room: 1.4,
    grab: Grab::Axis(1),
    pull: [0.0, -26.0],
    lines: &[
        "Drag an arrow to pull the faces out, or a square to follow two axes.",
        "Drag beside the arrows to go anywhere.",
        "Press X, Y or Z to follow an axis, and hold Shift to go slowly.",
        "Type a number for an exact length.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const INSET: Lesson = Lesson {
    chosen: Lesson::TOP,
    pull: [-14.0, 14.0],
    lines: &[
        "Select faces, then drag towards their middle to make smaller ones inside.",
        "Hold Shift to go slowly.",
        "Type a number for an exact length.",
        "Each face alone and the depth are in the settings of the last operation.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const BEVEL: Lesson = Lesson {
    selects: Domain::Edge,
    chosen: RIDGE,
    pull: [18.0, -18.0],
    lines: &[
        "Select edges, then drag away from them to cut them.",
        "Turn the wheel to add segments, for a round edge.",
        "Hold Shift to go slowly.",
        "Type a number for an exact length.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const LOOP_CUT: Lesson = Lesson {
    selects: Domain::Edge,
    chosen: Lesson::NOTHING,
    grab: Grab::Edge([0.5, 0.0, 0.5]),
    pull: [0.0, -28.0],
    lines: &[
        "Put the mouse on an edge to see the loop that crosses it.",
        "Press and drag to slide the loop, or click to leave it in the middle.",
        "Turn the wheel to cut several times.",
        "Escape or a right click leaves the loop in the middle.",
    ],
    ..Lesson::PLAIN
};

pub const PUSH: Lesson = Lesson {
    room: 0.9,
    pull: [7.0, -7.0],
    lines: &[
        "Drag away from the middle to swell what is selected, or towards it to make it thinner.",
        "Each vertex goes where the surface looks.",
        "Hold Shift to go slowly.",
        "Type a number for an exact length.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const SMOOTH: Lesson = Lesson {
    pieces: 3,
    pull: [30.0, -30.0],
    lines: &[
        "Drag away from the middle to smooth more, or towards it to smooth less.",
        "Turn the wheel to smooth several times.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const SLIDE_EDGES: Lesson = Lesson {
    selects: Domain::Edge,
    pieces: 2,
    chosen: BELT,
    pull: [0.0, -28.0],
    lines: &[
        "Select edges that follow each other, then drag them along the surface.",
        "Type a number between -1 and 1 for an exact place.",
        "Hold Shift to go slowly.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const SLIDE_VERTICES: Lesson = Lesson {
    selects: Domain::Vertex,
    pieces: 2,
    chosen: SUMMIT,
    pull: [26.0, 8.0],
    lines: &[
        "Drag the vertices along the edge that goes the most where the mouse goes.",
        "Hold Shift to go slowly.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const OFFSET_LOOPS: Lesson = Lesson {
    selects: Domain::Edge,
    pieces: 2,
    chosen: BELT,
    pull: [0.0, -22.0],
    lines: &[
        "Select a loop of edges, then drag to add one on each side.",
        "Type a number between 0 and 1 for an exact place.",
        "Hold Shift to go slowly.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const TO_SPHERE: Lesson = Lesson {
    pieces: 4,
    room: 0.5,
    pull: [34.0, -34.0],
    lines: &[
        "Drag away from the middle to make what is selected round.",
        "Type a number between 0 and 1 for an exact strength.",
        "Hold Shift to go slowly.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const SHEAR: Lesson = Lesson {
    pull: [34.0, 0.0],
    lines: &[
        "Drag to the side to lean what is selected, as the view shows it.",
        "Press X, Y or Z to choose between leaning to the side and upwards.",
        "Type a number for an exact angle.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const PUSH_PULL: Lesson = Lesson {
    pieces: 2,
    room: 0.9,
    pull: [10.0, -10.0],
    lines: &[
        "Drag to take the vertices away from the middle, or closer to it, all by the same length.",
        "Hold Shift to go slowly.",
        "Type a number for an exact length.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const RANDOMIZE: Lesson = Lesson {
    pieces: 4,
    pull: [7.0, -7.0],
    lines: &[
        "Drag away from the middle to move each vertex at random.",
        "Turn the wheel for other directions.",
        "Type a number for an exact length.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const RIP: Lesson = Lesson {
    selects: Domain::Vertex,
    pieces: 2,
    chosen: PARTING,
    grab: Grab::Axis(2),
    pull: [-20.0, 14.0],
    lines: &[
        "Select vertices or edges, then drag them to open the surface there.",
        "The side where the mouse goes is the one that moves.",
        "Press X, Y or Z to follow an axis, and hold Shift to go slowly.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const RIP_EXTEND: Lesson = Lesson {
    selects: Domain::Vertex,
    pieces: 2,
    chosen: CORNER,
    grab: Grab::Axis(0),
    pull: [30.0, 11.0],
    lines: &[
        "Drag vertices to pull another one out of each, which stays linked to it.",
        "Press X, Y or Z to follow an axis, and hold Shift to go slowly.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};
