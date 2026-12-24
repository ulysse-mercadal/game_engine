//! Draws frames from a [`Pipeline`](render_api::Pipeline).

mod error;
mod gpu;
pub mod graph;
mod memory;
mod nodes;
mod passes;
mod present;
mod readback;
mod renderer;
mod scene;
mod shaders;
mod timer;

pub use error::{GraphError, Problem};
pub use gpu::{Gpu, GpuError};
pub use memory::Image;
pub use present::Presenter;
pub use readback::Readback;
pub use renderer::{Renderer, SMOOTH_SENDING};
pub use shaders::ShaderFolder;

use engine_api::ExtensionPoint;
use engine_api::ecs::Definition;
use render_api::{Extractors, RenderNodes};

/// What a [`Renderer`] reads from plugins. The engine has to know, to refuse those that
/// were built against another version.
pub fn definitions() -> [Definition; 2] {
    [RenderNodes::definition(), Extractors::definition()]
}
