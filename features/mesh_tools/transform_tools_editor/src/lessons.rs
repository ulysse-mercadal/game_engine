//! The examples that show how to use the tools.

use modeling_editor_types::{Grab, Lesson};

pub const MOVE: Lesson = Lesson {
    chosen: Lesson::TOP,
    room: 0.8,
    grab: Grab::Axis(1),
    pull: [0.0, -20.0],
    lines: &[
        "Drag an arrow to follow an axis, or a square to follow two of them.",
        "Drag the point in the middle to go anywhere.",
        "Hold Shift to go slowly.",
        "With an arrow, type a number for an exact length.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const ROTATE: Lesson = Lesson {
    room: 0.7,
    grab: Grab::Axis(2),
    pull: [-22.0, 32.0],
    lines: &[
        "Drag a circle to turn around its axis, or the large one to turn in the view.",
        "Press X, Y or Z to change the axis, and hold Shift to go slowly.",
        "Type a number for an exact angle.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const RESIZE: Lesson = Lesson {
    chosen: Lesson::TOP,
    grab: Grab::Free,
    pull: [-12.0, 12.0],
    lines: &[
        "Drag a point to resize along an axis, or the circle to resize everything.",
        "Hold Shift to go slowly.",
        "Type a number: 2 for twice as large.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const ALL: Lesson = Lesson {
    chosen: Lesson::TOP,
    room: 0.9,
    grab: Grab::Axis(1),
    pull: [0.0, -14.0],
    lines: &[
        "Drag an arrow or a square to move.",
        "Drag a circle to turn.",
        "Drag a point to resize along an axis.",
        "Type a number for an exact value, except with a square.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const CAGE: Lesson = Lesson {
    room: 0.5,
    grab: Grab::Axis(0),
    pull: [24.0, 6.0],
    lines: &[
        "Drag a corner to resize everything, or the middle of a side for one axis.",
        "The other side does not move.",
        "Type a number: 2 for twice as large.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};

pub const SPIN: Lesson = Lesson {
    chosen: [[0.5, -0.5, -0.5], [0.5; 3]],
    cursor: Some([0.5, 0.9, 0.0]),
    room: 1.6,
    grab: Grab::Axis(2),
    pull: [-26.0, 46.0],
    lines: &[
        "Put the 3D cursor where the middle of the turn is, with Shift and the right button.",
        "Drag a circle to extrude the selection around its axis.",
        "The number of steps is in the settings of the tool.",
        "Type a number for an exact angle.",
        "Escape or a right click cancels.",
    ],
    ..Lesson::PLAIN
};
