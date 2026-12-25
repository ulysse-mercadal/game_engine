use crate::interface::{
    BUILT_IN, FIRST_FRAME, Field, ITERATION, Interface, Output as ShaderOutput,
};
use crate::settings::{OutputSettings, Settings};
use render_api::wgpu::{
    self, BindGroupDescriptor, BindGroupEntry, BindingResource, Buffer, BufferDescriptor,
    BufferUsages, Color, ColorTargetState, Device, FragmentState, RenderPassDescriptor,
    RenderPipeline, RenderPipelineDescriptor, SamplerDescriptor, ShaderModuleDescriptor,
    ShaderSource, TextureFormat, VertexState, include_wgsl,
};
use render_api::{
    Format, InputKind, InputPort, NodeDesc, Output, OutputPort, PassContext, PortResource,
    PrepareContext, RenderError, RenderNode, Size, TextureDesc, TextureWrite, Value, ValuePort,
    ValueType,
};

pub struct ShaderNode {
    settings: Settings,
    source: String,
    interface: Interface,
    outputs: Vec<OutputPort>,
    gpu: Option<GpuObjects>,
}

struct GpuObjects {
    pipeline: RenderPipeline,
    /// In the order of the interface.
    samplers: Vec<wgpu::Sampler>,
    uniform: Option<Buffer>,
}

impl ShaderNode {
    /// Checks the settings, and declares the outputs.
    ///
    /// # Arguments
    ///
    /// * `settings` - The settings of the node.
    /// * `source` - Text of the shader.
    /// * `interface` - What the shader asks for and gives.
    ///
    /// # Errors
    ///
    /// Fails if the settings are about something that the shader does not have, or if
    /// an output that does not give decimal numbers has neither a format nor an input
    /// to follow (`like`).
    pub fn new(
        settings: Settings,
        source: String,
        interface: Interface,
    ) -> Result<Self, RenderError> {
        check_names(&settings, &interface)?;
        let outputs = interface.outputs.iter();
        let outputs = outputs.map(|output| output_port(output, settings.outputs.get(&output.name)));
        Ok(Self {
            outputs: outputs.collect::<Result<_, _>>()?,
            settings,
            source,
            interface,
            gpu: None,
        })
    }

    fn values(&self) -> impl Iterator<Item = &Field> {
        let fields = self.interface.uniform.iter();
        let fields = fields.flat_map(|uniform| &uniform.fields);
        fields.filter(|field| !BUILT_IN.contains(&field.name.as_str()))
    }

    /// Compiles the shader.
    ///
    /// # Arguments
    ///
    /// * `context` - The device and the formats.
    fn create_pipeline(&self, context: &PrepareContext) -> RenderPipeline {
        let vertex = context
            .device
            .create_shader_module(include_wgsl!("fullscreen.wgsl"));
        let fragment = context.device.create_shader_module(ShaderModuleDescriptor {
            label: Some(&self.settings.shader),
            source: ShaderSource::Wgsl(self.source.as_str().into()),
        });
        context
            .device
            .create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(&self.settings.shader),
                layout: None,
                vertex: VertexState {
                    module: &vertex,
                    entry_point: None,
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(FragmentState {
                    module: &fragment,
                    entry_point: Some(&self.interface.entry),
                    compilation_options: Default::default(),
                    targets: &self.by_location(|output| {
                        let format = context.output(&output.name)?.texture()?;
                        Some(ColorTargetState::from(format))
                    }),
                }),
                multiview_mask: None,
                cache: None,
            })
    }

    /// The samplers of the shader, in the order of its interface.
    ///
    /// # Arguments
    ///
    /// * `device` - The device.
    fn create_samplers(&self, device: &Device) -> Vec<wgpu::Sampler> {
        let samplers = self.interface.samplers.iter();
        samplers
            .map(|sampler| {
                let settings = self.settings.samplers.get(&sampler.name);
                let settings = settings.copied().unwrap_or_default();
                let (filter, wrap) = (settings.filter.into(), settings.wrap.into());
                device.create_sampler(&SamplerDescriptor {
                    label: Some(&sampler.name),
                    address_mode_u: wrap,
                    address_mode_v: wrap,
                    mag_filter: filter,
                    min_filter: filter,
                    ..SamplerDescriptor::default()
                })
            })
            .collect()
    }

    /// Something for each location. A shader can leave some of them out.
    ///
    /// # Arguments
    ///
    /// * `get` - What to put at the location of an output.
    fn by_location<T>(&self, get: impl Fn(&ShaderOutput) -> Option<T>) -> Vec<Option<T>> {
        let outputs = &self.interface.outputs;
        let last = outputs.iter().map(|output| output.location).max();
        let at = |location| outputs.iter().find(|output| output.location == location);
        (0..=last.unwrap_or(0))
            .map(|location| at(location).and_then(&get))
            .collect()
    }

    /// The values of this frame, as the shader reads them. Empty if it reads none.
    ///
    /// # Arguments
    ///
    /// * `context` - What the pass knows of this frame.
    fn uniform_bytes(&self, context: &PassContext) -> Vec<u8> {
        let Some(uniform) = &self.interface.uniform else {
            return Vec::new();
        };
        let mut bytes = vec![0; uniform.size as usize];
        for field in &uniform.fields {
            let first_frame = u32::from(!context.empty_inputs.is_empty());
            let encoded = match field.name.as_str() {
                ITERATION => context.iteration.to_le_bytes().to_vec(),
                FIRST_FRAME => first_frame.to_le_bytes().to_vec(),
                name => {
                    let value = context.value(name);
                    value.map_or_else(Vec::new, |value| encode(value, field.kind))
                }
            };
            let start = field.offset as usize;
            bytes[start..start + encoded.len()].copy_from_slice(&encoded);
        }
        bytes
    }

    /// Everything that the shader reads. An input that is not linked is left out.
    ///
    /// # Arguments
    ///
    /// * `gpu` - What the node keeps on the card.
    /// * `context` - What the pass knows of this frame.
    fn bindings<'a>(
        &self,
        gpu: &'a GpuObjects,
        context: &PassContext<'a>,
    ) -> Vec<BindGroupEntry<'a>> {
        let inputs = self.interface.inputs.iter().filter_map(|input| {
            let resource = match context.input(&input.name)? {
                PortResource::Texture { view, .. } => BindingResource::TextureView(view),
                PortResource::Buffer(buffer) => buffer.as_entire_binding(),
            };
            Some((input.binding, resource))
        });
        let samplers = self.interface.samplers.iter().zip(&gpu.samplers);
        let samplers =
            samplers.map(|(sampler, it)| (sampler.binding, BindingResource::Sampler(it)));
        let uniform = self.interface.uniform.iter().zip(&gpu.uniform);
        let uniform = uniform.map(|(uniform, it)| (uniform.binding, it.as_entire_binding()));
        inputs
            .chain(samplers)
            .chain(uniform)
            .map(|(binding, resource)| BindGroupEntry { binding, resource })
            .collect()
    }
}

impl RenderNode for ShaderNode {
    fn describe(&self) -> NodeDesc {
        let inputs = self.interface.inputs.iter().map(|input| InputPort {
            name: input.name.clone(),
            kind: input.kind,
            optional: false,
        });
        let values = self.values().map(|field| ValuePort {
            name: field.name.clone(),
            kind: field.kind,
            default: zero(field.kind),
        });
        NodeDesc {
            inputs: inputs.collect(),
            outputs: self.outputs.clone(),
            values: values.collect(),
            features: self.interface.features,
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let uniform = self.interface.uniform.as_ref().map(|uniform| {
            context.device.create_buffer(&BufferDescriptor {
                label: Some(&self.settings.shader),
                size: uniform.size.into(),
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        self.gpu = Some(GpuObjects {
            pipeline: self.create_pipeline(context),
            samplers: self.create_samplers(context.device),
            uniform,
        });
        Ok(())
    }

    /// A shader without any variable has no group to bind.
    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        if let Some(uniform) = &gpu.uniform {
            let bytes = self.uniform_bytes(context);
            context.queue.write_buffer(uniform, 0, &bytes);
        }
        let entries = self.bindings(gpu, context);
        let group = (!entries.is_empty()).then(|| {
            context.device.create_bind_group(&BindGroupDescriptor {
                label: Some(&self.settings.shader),
                layout: &gpu.pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
        });
        let attachments =
            self.by_location(|output| Some(context.cleared(&output.name, Color::TRANSPARENT)));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some(&self.settings.shader),
            color_attachments: &attachments,
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&gpu.pipeline);
        if let Some(group) = &group {
            pass.set_bind_group(0, group, &[]);
        }
        pass.draw(0..3, 0..1);
        context.counts.add(1);
    }
}

/// Settings about something that the shader does not have are mistakes.
///
/// # Arguments
///
/// * `settings` - The settings of the node.
/// * `interface` - What the shader asks for and gives.
fn check_names(settings: &Settings, interface: &Interface) -> Result<(), RenderError> {
    let is_output = |name: &String| interface.outputs.iter().any(|it| it.name == *name);
    let is_sampler = |name: &String| interface.samplers.iter().any(|it| it.name == *name);
    let is_texture = |name: &String| {
        let mut inputs = interface.inputs.iter();
        inputs.any(|it| it.name == *name && it.kind != InputKind::Buffer)
    };
    let mut outputs = settings.outputs.keys();
    let mut followed = settings.outputs.values().filter_map(|it| it.like.as_ref());
    let mut samplers = settings.samplers.keys();
    if let Some(name) = outputs.find(|name| !is_output(name)) {
        return Err(RenderError::new(format!(
            "the shader has no output named `{name}`"
        )));
    }
    if let Some(name) = samplers.find(|name| !is_sampler(name)) {
        return Err(RenderError::new(format!(
            "the shader has no sampler named `{name}`"
        )));
    }
    if let Some(name) = followed.find(|name| !is_texture(name)) {
        return Err(RenderError::new(format!(
            "the shader has no texture named `{name}`"
        )));
    }
    Ok(())
}

/// An output of the node.
///
/// # Arguments
///
/// * `output` - The color that the shader gives.
/// * `settings` - Its settings, if there are some.
fn output_port(
    output: &ShaderOutput,
    settings: Option<&OutputSettings>,
) -> Result<OutputPort, RenderError> {
    let OutputSettings {
        format,
        like,
        scale,
    } = settings.cloned().unwrap_or_default();
    let scale = scale.unwrap_or(1.0);
    let format = match (format, &like) {
        (Some(format), _) => Format::Exact(format),
        (None, Some(input)) => Format::Input(input.clone()),
        (None, None) if output.is_float => Format::Exact(TextureFormat::Rgba16Float),
        (None, None) => {
            let message = format!("the output `{}` needs a format", output.name);
            return Err(RenderError::new(message));
        }
    };
    Ok(OutputPort {
        name: output.name.clone(),
        content: Output::Texture(TextureDesc {
            format,
            size: match like {
                Some(input) => Size::Input { input, scale },
                None => Size::Viewport { scale },
            },
            write: TextureWrite::Attachment,
        }),
    })
}

/// The value of a parameter that the pipeline does not give.
///
/// # Arguments
///
/// * `kind` - Its type.
fn zero(kind: ValueType) -> Value {
    match kind {
        ValueType::Bool => Value::Bool(false),
        ValueType::Int | ValueType::Uint | ValueType::Float => Value::Number(0.0),
        ValueType::Vec2 => Value::Vector(vec![0.0; 2]),
        ValueType::Vec3 => Value::Vector(vec![0.0; 3]),
        ValueType::Vec4 => Value::Vector(vec![0.0; 4]),
    }
}

/// Writes a value as the shader reads it.
///
/// # Arguments
///
/// * `value` - The value.
/// * `kind` - The type that the shader reads.
fn encode(value: &Value, kind: ValueType) -> Vec<u8> {
    match (value, kind) {
        (Value::Bool(value), _) => u32::from(*value).to_le_bytes().to_vec(),
        (Value::Number(value), ValueType::Int) => (*value as i32).to_le_bytes().to_vec(),
        (Value::Number(value), ValueType::Uint) => (*value as u32).to_le_bytes().to_vec(),
        (Value::Number(value), _) => (*value as f32).to_le_bytes().to_vec(),
        (Value::Vector(values), _) => values
            .iter()
            .flat_map(|value| (*value as f32).to_le_bytes())
            .collect(),
    }
}
