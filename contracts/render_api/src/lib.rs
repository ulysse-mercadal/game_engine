//! Contract between the renderer and the plugins that draw.
//!
//! A frame is described by a [`Pipeline`]: a graph where each node is a pass and
//! each link a texture or a buffer. A plugin adds passes by filling
//! [`RenderNodes`], and gives them data of the scene with [`Extractors`]. It draws
//! with the wgpu exported here, never with its own.

mod context;
mod error;
mod node;
mod pipeline;
mod port;
mod scene;
mod sending;
mod stats;
mod value;

pub use context::{
    CreateContext, PassContext, PortFormat, PortResource, PrepareContext, ShaderSource,
};
pub use error::RenderError;
pub use node::{NodeDesc, NodeKind, RenderNode, RenderNodes};
pub use pipeline::{
    Link, PIPELINE_VERSION, Pipeline, PipelineError, PipelineNode, Repeat, Variant,
};
pub use port::{
    BufferDesc, Format, InputKind, InputPort, Output, OutputPort, Size, TextureDesc, TextureKind,
    TextureWrite,
};
pub use scene::{ExtractContext, Extractor, Extractors, Lens, RenderInputs, Viewpoint};
pub use sending::Sending;
pub use stats::{DrawCounts, FrameStats, PassStats, PassTime, SceneCounts};
pub use value::{Value, ValuePort, ValueSource, ValueType};
pub use wgpu;
