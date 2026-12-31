//! What other plugins of the editor can add to the view of the scene: tools, ways to
//! draw, and what is drawn over the image.

mod actions;
mod asked;
mod asked_view;
mod change;
mod edits;
mod hierarchy;
mod hint;
mod layers;
mod marks;
mod overlay;
mod placing;
mod projection;
mod screen;
mod state;
mod tool;
mod view_box;
mod view_button;

pub use actions::{
    ActivateObjects, AddObject, Align, ChangeLayer, DeleteObjects, DuplicateObjects, MakeGroup,
    MoveObjects, RenameObject, SelectObjects, ShowObjects,
};
pub use asked::AskedName;
pub use asked_view::{AskedView, Side};
pub use change::{
    ObjectBefore, ObjectChange, place_objects, round_to, snap_angle, snap_move, snap_scale,
};
pub use edits::Axis;
pub use hierarchy::{ancestors, parent_of};
pub use hint::{corner_height, view_corner, view_hint};
pub use layers::{layer_label, layer_names, layer_of};
pub use marks::{Mark, MeshShape, MeshShapes, ViewMark, ViewMarks};
pub use overlay::{ViewMode, ViewModeUse, ViewModes, ViewOverlay, ViewOverlays};
pub use placing::{Move, ObjectPlace, PlaceObjects, Resize, Turn};
pub use projection::{Projection, Ray};
pub use screen::distance_to_line;
pub use state::{is_any_active, is_any_visible, is_hidden, is_inactive, set_active, set_hidden};
pub use tool::{
    Axes, FOCUS, RENDER, SELECT, Snap, ToolContext, ToolKey, ToolSettings, ToolView, ViewTool,
    ViewTools,
};
pub use view_box::{BoxSide, ViewBox, ViewBoxes};
pub use view_button::{
    ViewBar, ViewButton, ViewButtons, ViewDisplay, ViewDisplays, ViewMenuParts, action_list,
    view_list,
};
