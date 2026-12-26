//! The examples that show how to use the tools.

use editor_api::egui::Key;
use editor_api::ui_kit::{KeyHelp, KeyPart};
use modeling_editor_types::{Grab, Lesson};

pub const KNIFE: Lesson = Lesson {
    chosen: Lesson::NOTHING,
    grab: Grab::Line {
        places: &[
            [-0.1, 0.5, 0.5],
            [0.5, -0.1, 0.5],
            [0.5, 0.5, -0.1],
            [-0.1, 0.5, 0.5],
        ],
        is_dragged: false,
    },
    purpose: "Cuts from point to point",
    keys: &[
        KeyHelp {
            keys: &[KeyPart::Shift],
            effect: "Middle of the edges",
        },
        KeyHelp {
            keys: &[KeyPart::Command],
            effect: "Goes anywhere",
        },
        KeyHelp {
            keys: &[KeyPart::Key(Key::C)],
            effect: "Regular angles",
        },
        KeyHelp {
            keys: &[KeyPart::Key(Key::Z)],
            effect: "Cuts through the mesh",
        },
        KeyHelp {
            keys: &[KeyPart::RightButton],
            effect: "Starts another line",
        },
        KeyHelp {
            keys: &[KeyPart::Key(Key::Enter)],
            effect: "Makes the cut",
        },
        KeyHelp {
            keys: &[KeyPart::Key(Key::Escape)],
            effect: "Cancels",
        },
    ],
    ..Lesson::PLAIN
};

pub const BISECT: Lesson = Lesson {
    grab: Grab::Line {
        places: &[[-1.0, 0.25, 0.5], [1.1, 0.2, 0.5]],
        is_dragged: true,
    },
    purpose: "Cuts straight through",
    keys: &[KeyHelp {
        keys: &[KeyPart::Key(Key::Escape)],
        effect: "Cancels",
    }],
    ..Lesson::PLAIN
};
