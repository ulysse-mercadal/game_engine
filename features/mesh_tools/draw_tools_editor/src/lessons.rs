//! The examples that show how to use the tools.

use editor_api::egui::Key;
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
