use crate::{RenderError, Value};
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
        view: &'a TextureView,
        format: TextureFormat,
        size: [u32; 2],
    },
    Buffer(&'a Buffer),
}

/// Ports are looked up by name. An optional input that is not linked is absent.
type Ports<'a> = &'a [(&'a str, PortResource<'a>)];

/// What a node needs to create its GPU pipelines.
pub struct PrepareContext<'a> {
    pub device: &'a Device,
    pub queue: &'a Queue,
    formats: &'a [(&'a str, TextureFormat)],
}

impl<'a> PrepareContext<'a> {
    pub fn new(
        device: &'a Device,
        queue: &'a Queue,
        formats: &'a [(&'a str, TextureFormat)],
    ) -> Self {
        Self {
            device,
            queue,
            formats,
        }
    }

    /// Format of the texture behind a port. `None` for a buffer, or an input that is
    /// not linked. Inputs come first if an input and an output have the same name.
    pub fn format(&self, port: &str) -> Option<TextureFormat> {
        find(self.formats, port)
    }
}

/// What a node needs to draw one frame.
pub struct PassContext<'a> {
    pub device: &'a Device,
    pub queue: &'a Queue,
    pub encoder: &'a mut CommandEncoder,
    pub inputs: Ports<'a>,
    pub outputs: Ports<'a>,
    /// Every value that the node declared.
    pub values: &'a [(&'a str, &'a Value)],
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

    /// Depth attachment, cleared to a value or kept from the previous pass.
    ///
    /// Panics if the node has no such texture.
    pub fn depth(&self, output: &str, clear: Option<f32>) -> RenderPassDepthStencilAttachment<'a> {
        RenderPassDepthStencilAttachment {
            view: self.output_view(output),
            depth_ops: Some(Operations {
                load: clear.map_or(LoadOp::Load, LoadOp::Clear),
                store: StoreOp::Store,
            }),
            stencil_ops: None,
        }
    }

    fn color_attachment(&self, output: &str, load: LoadOp<Color>) -> RenderPassColorAttachment<'a> {
        RenderPassColorAttachment {
            view: self.output_view(output),
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load,
                store: StoreOp::Store,
            },
        }
    }

    fn output_view(&self, name: &str) -> &'a TextureView {
        match self.output(name) {
            Some(PortResource::Texture { view, .. }) => view,
            _ => panic!("the node has no texture output named `{name}`"),
        }
    }
}

fn find<T: Copy>(ports: &[(&str, T)], name: &str) -> Option<T> {
    let port = ports.iter().find(|(port, _)| *port == name);
    port.map(|(_, value)| *value)
}
