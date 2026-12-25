use crate::{
    CreateContext, InputPort, OutputPort, PassContext, PrepareContext, RenderError, ValuePort,
};
use engine_api::ecs::Definition;
use wgpu::{Features, Limits};

engine_api::extension_point! {
    /// Kinds of nodes that a pipeline can use.
    pub RenderNodes("render.nodes"): dyn NodeKind
}

/// A kind of node, such as "a fullscreen shader" or "a shadow map".
pub trait NodeKind: Send + Sync {
    /// Name written in pipeline files, prefixed by the plugin: `shadows.map`.
    fn id(&self) -> &str;

    /// Creates a node with the settings of the pipeline file. Called once for each
    /// iteration of a repeated node.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Settings of the node, and the files of the project.
    ///
    /// # Errors
    ///
    /// Fails if the settings are not valid.
    fn create(&self, ctx: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError>;
}

/// A pass of the frame.
pub trait RenderNode: Send + Sync {
    /// What it reads, writes and requires. Must not change during the life of the
    /// node.
    fn describe(&self) -> NodeDesc;

    /// Creates the GPU pipelines. Called before the first frame, then again only if
    /// what is behind a port changes. A resize does not call it.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The device, and what is behind each port.
    ///
    /// # Errors
    ///
    /// Fails if the node cannot work with what is behind its ports.
    fn prepare(&mut self, ctx: &PrepareContext) -> Result<(), RenderError>;

    /// Records the commands of one frame.
    ///
    /// It is also called once when the pipeline is loaded, to check that it works.
    /// These commands are never run.
    ///
    /// # Arguments
    ///
    /// * `ctx` - Where to record, and what is behind each port in this frame.
    fn record(&self, ctx: &mut PassContext);
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeDesc {
    pub inputs: Vec<InputPort>,
    pub outputs: Vec<OutputPort>,
    pub values: Vec<ValuePort>,
    /// Data of the scene that it reads: `Definition::resource::<SceneLights>()`.
    pub scene: Vec<Definition>,
    pub features: Features,
    /// Limits of the GPU that it needs, if it has special needs. All of them count, so
    /// start from `Limits::downlevel_webgl2_defaults()` for those that do not matter.
    pub limits: Option<Limits>,
}

impl NodeDesc {
    /// Finds an input.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the port.
    pub fn input(&self, name: &str) -> Option<&InputPort> {
        self.inputs.iter().find(|port| port.name == name)
    }

    /// Finds an output.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the port.
    pub fn output(&self, name: &str) -> Option<&OutputPort> {
        self.outputs.iter().find(|port| port.name == name)
    }

    /// Finds a value.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the port.
    pub fn value(&self, name: &str) -> Option<&ValuePort> {
        self.values.iter().find(|port| port.name == name)
    }
}
