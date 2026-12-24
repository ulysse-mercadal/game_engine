use crate::{DrawCounts, RenderError, RenderInputs, Value};
use engine_api::ecs::Resource;
use serde::de::DeserializeOwned;
use wgpu::{
    Buffer, Color, CommandEncoder, Device, LoadOp, Operations, Queue, RenderPassColorAttachment,
    RenderPassDepthStencilAttachment, StoreOp, TextureFormat, TextureView,
};

/// Gives the text of shaders from the path written in a pipeline.
pub trait ShaderSource {
    fn read(&self, path: &str) -> Result<String, RenderError>;
}

/// What a node is created from.
pub struct CreateContext<'a> {
    pub settings: &'a serde_json::Value,
    pub shaders: &'a dyn ShaderSource,
}

impl CreateContext<'_> {
    /// Reads the settings as a type of the plugin. A node without settings gives an
    /// empty object, so that `#[serde(default)]` fields work.
    pub fn settings<T: DeserializeOwned>(&self) -> Result<T, RenderError> {
        let settings = match self.settings {
            serde_json::Value::Null => serde_json::Value::Object(serde_json::Map::new()),
            settings => settings.clone(),
        };
        Ok(serde_json::from_value(settings)?)
    }
}

/// The texture or buffer behind a port during a frame.
#[derive(Clone, Copy, Debug)]
pub enum PortResource<'a> {
    Texture {
        /// An input only sees the depth of a texture that also has a stencil.
        view: &'a TextureView,
        format: TextureFormat,
        size: [u32; 2],
    },
    Buffer(&'a Buffer),
}

/// Ports are looked up by name. An optional input that is not linked is absent.
type Ports<'a, T> = &'a [(&'a str, T)];

/// What is behind a port, known before any frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortFormat {
    Texture(TextureFormat),
    Buffer,
}

impl PortFormat {
    pub fn texture(self) -> Option<TextureFormat> {
        match self {
            Self::Texture(format) => Some(format),
            Self::Buffer => None,
        }
    }
}

/// What a node needs to create its GPU pipelines.
pub struct PrepareContext<'a> {
    pub device: &'a Device,
    pub queue: &'a Queue,
    pub inputs: Ports<'a, PortFormat>,
    pub outputs: Ports<'a, PortFormat>,
}

impl PrepareContext<'_> {
    /// `None` if nothing is linked to the input.
    pub fn input(&self, name: &str) -> Option<PortFormat> {
        find(self.inputs, name)
    }

    pub fn output(&self, name: &str) -> Option<PortFormat> {
        find(self.outputs, name)
    }
}

/// What a node needs to draw one frame.
pub struct PassContext<'a> {
    pub device: &'a Device,
    pub queue: &'a Queue,
    pub encoder: &'a mut CommandEncoder,
    pub inputs: Ports<'a, PortResource<'a>>,
    pub outputs: Ports<'a, PortResource<'a>>,
    /// Inputs that read a previous frame which was never drawn. They are full of
    /// zeros. This happens at the start, and when the size changes.
    pub empty_inputs: &'a [&'a str],
    /// Every value that the node declared.
    pub values: &'a [(&'a str, &'a Value)],
    pub scene: &'a RenderInputs,
    /// Where the node adds what it draws.
    pub counts: &'a DrawCounts,
    /// From 0, for a node that the pipeline repeats.
    pub iteration: u32,
}

impl<'a> PassContext<'a> {
    pub fn input(&self, name: &str) -> Option<PortResource<'a>> {
        find(self.inputs, name)
    }

    pub fn output(&self, name: &str) -> Option<PortResource<'a>> {
        find(self.outputs, name)
    }

    pub fn value(&self, name: &str) -> Option<&'a Value> {
        find(self.values, name)
    }

    /// Data of the scene, if the node declared it. `None` if there is nothing of the
    /// kind in the scene.
    pub fn scene<R: Resource>(&self) -> Option<&'a R> {
        self.scene.get()
    }

    /// Whether an input reads a previous frame that was never drawn.
    pub fn is_empty(&self, input: &str) -> bool {
        self.empty_inputs.contains(&input)
    }

    /// Attachment that clears an output, then keeps what the pass draws.
    ///
    /// Panics if the node has no such texture.
    pub fn cleared(&self, output: &str, color: Color) -> RenderPassColorAttachment<'a> {
        self.color_attachment(output, LoadOp::Clear(color))
    }

    /// Attachment that draws over an output declared as
    /// [`Output::Updated`](crate::Output::Updated).
    ///
    /// Panics if the node has no such texture.
    pub fn updated(&self, output: &str) -> RenderPassColorAttachment<'a> {
        self.color_attachment(output, LoadOp::Load)
    }

    /// Depth attachment, cleared to a value or kept from the previous pass. If the
    /// format has a stencil, it is cleared to 0 or kept in the same way.
    ///
    /// Panics if the node has no such texture.
    pub fn depth(&self, output: &str, clear: Option<f32>) -> RenderPassDepthStencilAttachment<'a> {
        let (view, format) = self.output_texture(output);
        let stencil = Operations {
            load: clear.map_or(LoadOp::Load, |_| LoadOp::Clear(0)),
            store: StoreOp::Store,
        };
        RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(Operations {
                load: clear.map_or(LoadOp::Load, LoadOp::Clear),
                store: StoreOp::Store,
            }),
            stencil_ops: format.has_stencil_aspect().then_some(stencil),
        }
    }

    fn color_attachment(&self, output: &str, load: LoadOp<Color>) -> RenderPassColorAttachment<'a> {
        RenderPassColorAttachment {
            view: self.output_texture(output).0,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load,
                store: StoreOp::Store,
            },
        }
    }

    fn output_texture(&self, name: &str) -> (&'a TextureView, TextureFormat) {
        match self.output(name) {
            Some(PortResource::Texture { view, format, .. }) => (view, format),
            _ => panic!("the node has no texture output named `{name}`"),
        }
    }
}

fn find<T: Copy>(ports: &[(&str, T)], name: &str) -> Option<T> {
    let port = ports.iter().find(|(port, _)| *port == name);
    port.map(|(_, value)| *value)
}
