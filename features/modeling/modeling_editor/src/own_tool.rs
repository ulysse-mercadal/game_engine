//! The tools that the workspace has by itself: what the left button of the mouse selects, and the cursor.

use crate::own_lessons;
use editor_api::ui_kit::Icon;
use modeling_editor_types::{MeshToolLook, WorkOn, families, sections};

const BY_CLICK: &str = "By click";

/// A tool of the workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OwnTool {
    /// A click selects, and a drag draws a box. It is what the user has without a tool.
    Select,
    /// A drag moves what is under the mouse.
    Grab,
    /// Paints the selection with a circle.
    Circle,
    Lasso,
    Cursor,
}

impl OwnTool {
    pub const ALL: [Self; 5] = [
        Self::Select,
        Self::Grab,
        Self::Circle,
        Self::Lasso,
        Self::Cursor,
    ];

    /// How the user finds it.
    ///
    /// # Arguments
    ///
    /// * `work_on` - What the user changes. Only a mesh has boxes.
    pub fn look(self, work_on: WorkOn) -> MeshToolLook {
        let look = |id, label, icon, order| {
            MeshToolLook::new(id, label, icon, &sections::SELECT, order)
                .in_family(&families::SELECT)
                .selects()
                .taught_by(own_lessons::lesson(self))
        };
        match self {
            Self::Select if work_on == WorkOn::Objects => {
                look("modeling.select", BY_CLICK, Icon::Select, 0).taught_by(own_lessons::CLICK)
            }
            Self::Select => look("modeling.select", "Box", Icon::SelectBox, 10),
            Self::Grab => look("modeling.grab", BY_CLICK, Icon::Select, 0).only_on(WorkOn::Mesh),
            Self::Circle => {
                look("modeling.circle", "Circle", Icon::SelectCircle, 20).only_on(WorkOn::Mesh)
            }
            Self::Lasso => look("modeling.lasso", "Lasso", Icon::Lasso, 30).only_on(WorkOn::Mesh),
            Self::Cursor => {
                let (label, icon) = ("3D cursor", Icon::Cursor);
                MeshToolLook::new("modeling.cursor", label, icon, &sections::SELECT, 40)
                    .taught_by(own_lessons::lesson(self))
            }
        }
    }

    /// How to use it, in English. `None` for what the user has without a tool.
    pub fn help(self) -> Option<&'static str> {
        match self {
            Self::Select => None,
            Self::Grab => Some("Click to select, or drag something to move it."),
            Self::Circle => Some(
                "Drag to select: Shift adds, Ctrl removes. The wheel changes the size meanwhile.",
            ),
            Self::Lasso => Some("Drag around what to select: Shift adds, Ctrl removes."),
            Self::Cursor => {
                Some("Click to place the cursor. Shift and a right click do it without the tool.")
            }
        }
    }
}
