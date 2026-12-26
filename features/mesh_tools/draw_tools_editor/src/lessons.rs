//! The examples that show how to use the tools.

use modeling_editor_types::{Grab, Lesson};

pub const BUILD: Lesson = Lesson {
    is_open: true,
    chosen: Lesson::NOTHING,
    grab: Grab::Line {
        places: &[[-0.05, 0.5, 0.15]],
        is_dragged: false,
    },
    lines: &[
        "Click beside an open edge to add a face between this edge and the mouse.",
        "Click a vertex to link the edge to it.",
        "Drag a vertex to move it.",
        "Hold Shift and click to remove a vertex or a face.",
    ],
    ..Lesson::PLAIN
};
