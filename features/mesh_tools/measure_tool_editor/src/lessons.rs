//! The example that shows how to use the tool.

use modeling_editor_types::{Grab, Lesson};

pub const MEASURE: Lesson = Lesson {
    chosen: Lesson::NOTHING,
    grab: Grab::Line {
        places: &[[-0.5, -0.5, 0.5], [0.5, 0.5, 0.5]],
        is_dragged: true,
    },
    lines: &[
        "Drag from a place to another to read the distance.",
        "Drag the middle of a ruler to read an angle.",
        "In a mesh that you edit, the ends hold to the vertices and the edges.",
        "There, hold Shift for the middles of the edges, or Ctrl to go anywhere.",
        "Delete removes the last ruler that you touched.",
        "Rulers are still there the next time that you take the tool.",
    ],
    ..Lesson::PLAIN
};
