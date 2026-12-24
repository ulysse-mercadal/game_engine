use render_api::wgpu::{TextureFormat, TextureUsages};

/// Everything to do to draw a frame, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub resources: Vec<Resource>,
    /// Textures shared by the resources that do not outlive the frame.
    pub textures: Vec<TextureSlot>,
    /// Buffers shared in the same way, by size.
    pub buffers: Vec<u64>,
    /// Index of the resource to show.
    pub output: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub id: StepId,
    /// In the order of the description of the node, without unlinked inputs.
    pub inputs: Vec<(String, Access)>,
    pub outputs: Vec<(String, Access)>,
}

/// One run of a node.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StepId {
    pub node: String,
    pub iteration: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// Index in [`Plan::resources`].
    pub resource: usize,
    /// Reads what it was during the previous frame.
    pub previous: bool,
}

/// A texture or a buffer produced during the frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    /// The pass that creates it, and the name of its output.
    pub created_by: (StepId, String),
    pub desc: ResourceDesc,
    pub slot: Slot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceDesc {
    Texture(TextureSlot),
    /// Size in bytes.
    Buffer(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureSlot {
    pub format: TextureFormat,
    pub size: [u32; 2],
    pub usage: TextureUsages,
}

/// Where a resource lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// Index in [`Plan::textures`] or [`Plan::buffers`].
    Shared(usize),
    /// Kept for the next frame, so it has two copies of its own.
    History,
}
