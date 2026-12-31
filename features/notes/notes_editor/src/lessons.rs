//! The examples that show how to use the tools.

use editor_api::egui::Key;
use editor_api::ui_kit::{KeyHelp, KeyPart};
use modeling_editor_types::{Grab, Lesson};

/// A line that is drawn by hand on the front of the cube.
pub const SCRIBBLE: &[[f32; 3]] = &[
    [-0.38, 0.0, 0.5],
    [-0.31, 0.17, 0.5],
    [-0.23, 0.22, 0.5],
    [-0.15, 0.12, 0.5],
    [-0.08, -0.08, 0.5],
    [0.0, -0.2, 0.5],
    [0.08, -0.17, 0.5],
    [0.15, 0.0, 0.5],
    [0.22, 0.17, 0.5],
    [0.3, 0.2, 0.5],
    [0.38, 0.05, 0.5],
];

/// What every example has.
const NOTE: Lesson = Lesson {
    chosen: Lesson::NOTHING,
    room: 0.0,
    ..Lesson::PLAIN
};

pub const FREE: Lesson = Lesson {
    grab: Grab::Line {
        places: SCRIBBLE,
        is_dragged: true,
    },
    purpose: "Draws a note by hand on the objects",
    ..NOTE
};

pub const STRAIGHT: Lesson = Lesson {
    grab: Grab::Line {
        places: &[[-0.35, -0.3, 0.5], [0.35, 0.3, 0.5]],
        is_dragged: true,
    },
    purpose: "Draws a straight line",
    ..NOTE
};

pub const POLYGON: Lesson = Lesson {
    grab: Grab::Line {
        places: &[
            [-0.3, -0.3, 0.5],
            [0.35, -0.2, 0.5],
            [0.25, 0.3, 0.5],
            [-0.3, 0.2, 0.5],
        ],
        is_dragged: false,
    },
    purpose: "Draws a shape from point to point",
    keys: &[
        KeyHelp {
            keys: &[KeyPart::Key(Key::Enter)],
            effect: "Ends the line",
        },
        KeyHelp {
            keys: &[KeyPart::Key(Key::Escape)],
            effect: "Cancels",
        },
    ],
    ..NOTE
};

pub const ERASER: Lesson = Lesson {
    grab: Grab::Line {
        places: SCRIBBLE,
        is_dragged: true,
    },
    purpose: "Erases what the mouse goes over",
    ..NOTE
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a click on the first corner closes it.
    #[test]
    fn enter_ends_the_line_of_a_polygon_note() {
        let is_enter = |help: &&KeyHelp| help.keys == [KeyPart::Key(Key::Enter)];
        let help = POLYGON.keys.iter().find(is_enter).unwrap();
        assert_eq!(help.effect, "Ends the line");
    }
}
