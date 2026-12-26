//! The examples that show how to use the tools.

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
    lines: &[
        "Click from point to point to draw the cut. It holds to the edges and the vertices.",
        "Press Enter to cut, and Escape to give up.",
        "A right click starts another line, and a double click ends on the first point.",
        "Hold Shift for the middles of the edges, or Ctrl to go anywhere.",
        "After the first point, C keeps regular angles, and Z cuts through the mesh.",
    ],
    ..Lesson::PLAIN
};

pub const BISECT: Lesson = Lesson {
    grab: Grab::Line {
        places: &[[-1.0, 0.25, 0.5], [1.1, 0.2, 0.5]],
        is_dragged: true,
    },
    lines: &[
        "Drag a line over what is selected. Select it before you take the tool.",
        "The cut goes straight ahead, as you see it.",
        "To remove a side or to fill the cut, use the settings of the tool.",
        "Escape cancels.",
    ],
    ..Lesson::PLAIN
};
