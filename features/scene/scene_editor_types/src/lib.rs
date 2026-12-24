//! What other plugins of the editor can add to the view of the scene: tools, ways to
//! draw, and what is drawn over the image.

mod overlay;
mod projection;
mod tool;

pub use overlay::{ViewMode, ViewModes, ViewOverlay, ViewOverlays};
pub use projection::{Projection, Ray};
pub use tool::{SELECT, Snap, ToolContext, ToolSettings, ViewTool, ViewTools};
