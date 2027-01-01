//! The examples that show how to use the tools.

use editor_api::ui_kit::{KeyHelp, KeyPart};
use modeling_editor_types::{Grab, Lesson};

pub const BUILD: Lesson = Lesson {
    is_open: true,
    chosen: Lesson::NOTHING,
    grab: Grab::Line {
        places: &[[-0.05, 0.5, 0.15]],
        is_dragged: false,
    },
    purpose: "Adds faces to an open edge",
    keys: &[
        KeyHelp {
            keys: &[KeyPart::Shift],
            effect: "Removes with a click",
        },
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};

pub const SHAPE: Lesson = Lesson {
    chosen: Lesson::NOTHING,
    room: 0.0,
    grab: Grab::Line {
        places: &[[-0.5, -0.4, -0.5], [0.5, -0.4, 0.5], [0.5, 0.4, 0.5]],
        is_dragged: true,
    },
    purpose: "Draws the base, then the height",
    keys: &[
        KeyHelp {
            keys: &[KeyPart::Shift],
            effect: "Equal sides",
        },
        KeyHelp {
            keys: &[KeyPart::Alt],
            effect: "From the center",
        },
        KeyHelp {
            keys: &[KeyPart::Command],
            effect: "Goes by steps",
        },
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};
