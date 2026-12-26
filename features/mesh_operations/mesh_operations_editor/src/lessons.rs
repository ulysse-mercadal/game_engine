//! The examples that show how to use the operations that are tools.

use edit_mesh_types::Domain;
use editor_api::egui::Key;
use editor_api::ui_kit::{KeyHelp, KeyPart};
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
    purpose: "Pulls the selection out",
    keys: &[Lesson::AXES, Lesson::SLOW, Lesson::LENGTH, Lesson::CANCEL],
    ..Lesson::PLAIN
};

pub const INSET: Lesson = Lesson {
    chosen: Lesson::TOP,
    pull: [-14.0, 14.0],
    purpose: "Adds a smaller face inside",
    keys: &[Lesson::SLOW, Lesson::LENGTH, Lesson::CANCEL],
    ..Lesson::PLAIN
};

pub const BEVEL: Lesson = Lesson {
    selects: Domain::Edge,
    chosen: RIDGE,
    pull: [18.0, -18.0],
    purpose: "Cuts the selected edges",
    keys: &[
        Lesson::wheel("Adds segments"),
        Lesson::SLOW,
        Lesson::LENGTH,
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const LOOP_CUT: Lesson = Lesson {
    selects: Domain::Edge,
    chosen: Lesson::NOTHING,
    grab: Grab::Edge([0.5, 0.0, 0.5]),
    pull: [0.0, -28.0],
    purpose: "Adds a cut all around",
    keys: &[
        Lesson::wheel("Changes the count"),
        Lesson::SLOW,
        Lesson::number("Place from -1 to 1"),
        KeyHelp {
            effect: "Leaves it in the middle",
            ..Lesson::CANCEL
        },
    ],
    ..Lesson::PLAIN
};

pub const PUSH: Lesson = Lesson {
    room: 0.9,
    pull: [7.0, -7.0],
    purpose: "Swells or thins the selection",
    keys: &[Lesson::SLOW, Lesson::LENGTH, Lesson::CANCEL],
    ..Lesson::PLAIN
};

pub const SMOOTH: Lesson = Lesson {
    pieces: 3,
    pull: [30.0, -30.0],
    purpose: "Softens the relief",
    keys: &[
        Lesson::wheel("Smooths several times"),
        Lesson::SLOW,
        Lesson::number("Strength from 0 to 1"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const SLIDE_EDGES: Lesson = Lesson {
    selects: Domain::Edge,
    pieces: 2,
    chosen: BELT,
    pull: [0.0, -28.0],
    purpose: "Slides edges along the surface",
    keys: &[
        Lesson::SLOW,
        Lesson::number("Place from -1 to 1"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const SLIDE_VERTICES: Lesson = Lesson {
    selects: Domain::Vertex,
    pieces: 2,
    chosen: SUMMIT,
    pull: [26.0, 8.0],
    purpose: "Slides vertices along an edge",
    keys: &[
        Lesson::SLOW,
        Lesson::number("Place from 0 to 1"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const OFFSET_LOOPS: Lesson = Lesson {
    selects: Domain::Edge,
    pieces: 2,
    chosen: BELT,
    pull: [0.0, -22.0],
    purpose: "Adds a loop on each side",
    keys: &[
        Lesson::SLOW,
        Lesson::number("Place from 0 to 1"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const TO_SPHERE: Lesson = Lesson {
    pieces: 4,
    room: 0.5,
    pull: [34.0, -34.0],
    purpose: "Makes the selection round",
    keys: &[
        Lesson::SLOW,
        Lesson::number("Strength from 0 to 1"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const SHEAR: Lesson = Lesson {
    pull: [34.0, 0.0],
    purpose: "Leans the selection",
    keys: &[
        KeyHelp {
            keys: &[
                KeyPart::Key(Key::X),
                KeyPart::Key(Key::Y),
                KeyPart::Key(Key::Z),
            ],
            effect: "Sideways or upwards",
        },
        Lesson::SLOW,
        Lesson::ANGLE,
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const PUSH_PULL: Lesson = Lesson {
    pieces: 2,
    room: 0.9,
    pull: [10.0, -10.0],
    purpose: "Moves away from the middle",
    keys: &[Lesson::SLOW, Lesson::LENGTH, Lesson::CANCEL],
    ..Lesson::PLAIN
};

pub const RANDOMIZE: Lesson = Lesson {
    pieces: 4,
    pull: [7.0, -7.0],
    purpose: "Moves each vertex at random",
    keys: &[
        Lesson::wheel("Other directions"),
        Lesson::SLOW,
        Lesson::number("Largest length"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const RIP: Lesson = Lesson {
    selects: Domain::Vertex,
    pieces: 2,
    chosen: PARTING,
    grab: Grab::Axis(2),
    pull: [-20.0, 14.0],
    purpose: "Opens the surface",
    keys: &[
        Lesson::AXES,
        Lesson::SLOW,
        Lesson::number("Length along the axis"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const RIP_EXTEND: Lesson = Lesson {
    selects: Domain::Vertex,
    pieces: 2,
    chosen: CORNER,
    grab: Grab::Axis(0),
    pull: [30.0, 11.0],
    purpose: "Pulls a vertex out of each one",
    keys: &[
        Lesson::AXES,
        Lesson::SLOW,
        Lesson::number("Length along the axis"),
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};
