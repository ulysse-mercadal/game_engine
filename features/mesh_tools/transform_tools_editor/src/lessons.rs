//! The examples that show how to use the tools.

use editor_api::ui_kit::{KeyHelp, KeyPart};
use modeling_editor_types::{Grab, Lesson};

pub const MOVE: Lesson = Lesson {
    chosen: Lesson::TOP,
    room: 0.8,
    grab: Grab::Axis(1),
    pull: [0.0, -20.0],
    purpose: "Moves the selection",
    keys: &[
        Lesson::AXES,
        Lesson::SLOW,
        Lesson::number("Length along the axis"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const ROTATE: Lesson = Lesson {
    room: 0.7,
    grab: Grab::Axis(2),
    pull: [-22.0, 32.0],
    purpose: "Turns the selection",
    keys: &[Lesson::AXES, Lesson::SLOW, Lesson::ANGLE, Lesson::CANCEL],
    ..Lesson::PLAIN
};

pub const RESIZE: Lesson = Lesson {
    chosen: Lesson::TOP,
    grab: Grab::Free,
    pull: [-12.0, 12.0],
    purpose: "Resizes the selection",
    keys: &[
        Lesson::AXES,
        Lesson::SLOW,
        Lesson::number("2 doubles the size"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const ALL: Lesson = Lesson {
    chosen: Lesson::TOP,
    room: 0.9,
    grab: Grab::Axis(1),
    pull: [0.0, -14.0],
    purpose: "Moves, turns and resizes",
    keys: &[
        Lesson::AXES,
        Lesson::SLOW,
        Lesson::number("Exact value"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const CAGE: Lesson = Lesson {
    room: 0.5,
    grab: Grab::Axis(0),
    pull: [24.0, 6.0],
    purpose: "Resizes from the other side",
    keys: &[
        Lesson::AXES,
        Lesson::SLOW,
        Lesson::number("2 doubles the size"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const SPIN: Lesson = Lesson {
    chosen: [[0.5, -0.5, -0.5], [0.5; 3]],
    cursor: Some([0.5, 0.9, 0.0]),
    room: 1.6,
    grab: Grab::Axis(2),
    pull: [-26.0, 46.0],
    purpose: "Extrudes around the 3D cursor",
    keys: &[
        KeyHelp {
            keys: &[KeyPart::Shift, KeyPart::RightButton],
            effect: "Places the cursor",
        },
        Lesson::AXES,
        Lesson::SLOW,
        Lesson::ANGLE,
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};
