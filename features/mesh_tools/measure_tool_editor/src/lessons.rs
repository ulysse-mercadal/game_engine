//! The example that shows how to use the tool.

use editor_api::egui::Key;
use editor_api::ui_kit::{KeyHelp, KeyPart};
use modeling_editor_types::{Grab, Lesson};

pub const MEASURE: Lesson = Lesson {
    chosen: Lesson::NOTHING,
    grab: Grab::Line {
        places: &[[-0.5, -0.5, 0.5], [0.5, 0.5, 0.5]],
        is_dragged: true,
    },
    purpose: "Reads a distance or an angle",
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
            keys: &[KeyPart::Key(Key::Delete)],
            effect: "Removes the ruler",
        },
        Lesson::CANCEL,
    ],
    ..Lesson::PLAIN
};
