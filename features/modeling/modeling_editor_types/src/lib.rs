//! What the plugins that bring modifiers and operations tell to the workspace of modeling.

mod actions;
mod binding;
mod check_look;
mod cursor;
mod gizmo;
mod handle;
mod kept;
mod last;
mod lesson;
mod magnet_option;
mod menu_action;
mod menu_head;
mod mesh;
mod mesh_tool;
mod modifier;
mod modifier_part;
mod operate;
mod operation;
mod pivot;
mod quiet;
mod readable;
mod running;
mod sample;
mod shape_to_draw;
mod sketch;
mod start_motion;
mod steps;
mod switch;
mod tool_choices;
mod tool_section;
mod vertex_groups;

pub use actions::MakeMeshEditable;
pub use binding::{BindTarget, BoundModifier, ModifierBinding, ModifierBindings, with_settings};
pub use check_look::{CheckLook, CheckLooks};
pub use cursor::{CopiedNormal, Cursor};
pub use gizmo::Gizmo;
pub use handle::{Handle, Shape, along, color_of, on_screen, ring, use_handles};
pub use kept::KeptSettings;
pub use last::LastOperation;
pub use lesson::{Drawn, Grab, Lesson};
pub use magnet_option::{MagnetOption, MagnetOptions};
pub use menu_action::{MenuAction, MenuActions, WorkOn};
pub use menu_head::{MenuHead, MenuHeads};
pub use mesh::MeshToChange;
pub use mesh_tool::{
    Aimed, HeldTool, MeshInView, MeshSight, MeshTool, MeshToolContext, MeshToolLook, MeshTools,
    ToolOperation, ToolStep,
};
pub use modifier::{ModifierLesson, ModifierLook, ModifierLooks, fade_field};
pub use modifier_part::{ModifierPart, ModifierParts};
pub use operate::{
    AddMesh, ChangeLast, Operate, ReadyOperation, base_of, counts, new_mesh, operation_descriptor,
    operation_look,
};
pub use operation::{
    Carried, Given, MotionHandle, OperationEntry, OperationLook, OperationLooks, OperationMenu,
    RightClick, Target, menus,
};
pub use pivot::{Pivot, active_place};
pub use quiet::Quiet;
pub use readable::{readable_area, readable_length};
pub use running::{RunningOperation, apply_operation, find_operation, missing};
pub use sample::{Paint, Sample, SampleObject};
pub use shape_to_draw::ShapeToDraw;
pub use sketch::Sketch;
pub use start_motion::{HeldAxis, StartMotion};
pub use steps::{InSteps, NewModifier, Steps, Stored, ancestors};
pub use switch::Switch;
pub use tool_choices::ToolChoices;
pub use tool_section::{ToolFamily, ToolSection, families, sections};
pub use vertex_groups::{group_choices, group_field, group_names};

/// Id of the workspace.
pub const MODELING: &str = "modeling";
