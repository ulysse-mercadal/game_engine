use crate::error::{GraphError, Problem, none_or};
use crate::graph::{Access, Capabilities, Plan, ResourceDesc, Step, compile};
use crate::memory::{Image, Memory};
use crate::nodes::{Formats, LoadedNode, LoadedPass, call, create_nodes};
use engine_api::Extensions;
use render_api::wgpu::{
    Adapter, CommandBuffer, CommandEncoderDescriptor, Device, ErrorFilter, Queue,
};
use render_api::{
    NodeDesc, PassContext, Pipeline, PipelineNode, PortFormat, PrepareContext, ShaderSource, Value,
    ValueSource,
};
use std::collections::BTreeMap;

/// Draws frames with a pipeline that can be replaced at any time.
///
/// When something is wrong, in a new pipeline or while drawing, the last good image
/// stays available.
pub struct Renderer {
    device: Device,
    queue: Queue,
    capabilities: Capabilities,
    loaded: Option<Loaded>,
    /// Parameters changed since the start. They are kept when the pipeline is
    /// loaded again.
    changed: BTreeMap<String, Value>,
    /// Number of frames drawn.
    frame: u64,
    image: Option<Image>,
}

struct Loaded {
    pipeline: Pipeline,
    nodes: BTreeMap<String, LoadedNode>,
    /// Current value of every parameter.
    parameters: BTreeMap<String, Value>,
    size: [u32; 2],
    plan: Plan,
    memory: Memory,
    /// A node was turned on or off since the plan was made.
    outdated: bool,
    /// Why drawing stopped. Trying again every frame would fail in the same way.
    failure: Option<Vec<GraphError>>,
}

impl Renderer {
    /// `device` must have been opened from `adapter`.
    pub fn new(adapter: &Adapter, device: Device, queue: Queue) -> Self {
        Self {
            capabilities: Capabilities::new(adapter, &device),
            device,
            queue,
            loaded: None,
            changed: BTreeMap::new(),
            frame: 0,
            image: None,
        }
    }

    /// Replaces the pipeline. Everything that can fail is tried now, for an image of
    /// `size` pixels. If something does, the previous pipeline stays in use.
    ///
    /// Must be called again when a plugin that provides nodes is reloaded.
    pub fn load(
        &mut self,
        pipeline: Pipeline,
        extensions: &Extensions,
        shaders: &dyn ShaderSource,
        size: [u32; 2],
    ) -> Result<(), Vec<GraphError>> {
        let mut nodes = create_nodes(&pipeline, extensions, shaders, &self.capabilities)?;
        let mut parameters = pipeline.parameters.clone();
        for (name, value) in &self.changed {
            if check_parameter(&pipeline, &nodes, name, value).is_ok() {
                parameters.insert(name.clone(), value.clone());
            }
        }
        let plan = self.plan(&pipeline, &nodes, &parameters, size)?;
        let nothing = Memory::default();
        let old = self.loaded.as_ref().map_or(&nothing, |old| &old.memory);
        let memory = self.allocate(&plan, old)?;
        self.prepare(&plan, &mut nodes)?;
        let loaded = Loaded {
            pipeline,
            nodes,
            parameters,
            size,
            plan,
            memory,
            outdated: false,
            failure: None,
        };
        // Not submitted: this only checks that every node can draw.
        self.record(&loaded)?;
        self.loaded = Some(loaded);
        Ok(())
    }

    /// Changes parameters of the pipeline from the next frame. If it cannot work with
    /// them, for example because a node that is turned off is needed, none changes.
    pub fn set_parameters<'a>(
        &mut self,
        values: impl IntoIterator<Item = (&'a str, Value)>,
    ) -> Result<(), Vec<GraphError>> {
        let values = values.into_iter();
        let values: BTreeMap<_, _> = values.map(|(name, it)| (name.to_owned(), it)).collect();
        let Some(loaded) = &self.loaded else {
            let unknown = values.into_keys().map(Problem::UnknownParameter);
            return none_or(unknown.map(GraphError::global).collect());
        };
        let turns_nodes = self.check_parameters(loaded, &values)?;
        self.changed.extend(values.clone());
        if let Some(loaded) = &mut self.loaded {
            loaded.parameters.extend(values);
            loaded.outdated |= turns_nodes;
        }
        Ok(())
    }

    /// Returns whether the new values turn a node on or off.
    fn check_parameters(
        &self,
        loaded: &Loaded,
        values: &BTreeMap<String, Value>,
    ) -> Result<bool, Vec<GraphError>> {
        let Loaded {
            pipeline,
            nodes,
            parameters,
            size,
            ..
        } = loaded;
        let checks = values.iter();
        let checks = checks.map(|(name, value)| check_parameter(pipeline, nodes, name, value));
        let problems = checks.filter_map(Result::err);
        none_or(problems.map(GraphError::global).collect())?;
        let changes = |name| values.contains_key(name) && values.get(name) != parameters.get(name);
        let mut switches = pipeline
            .nodes
            .values()
            .filter_map(|node| node.when.as_ref());
        let turns_nodes = switches.any(changes);
        if turns_nodes {
            let mut parameters = parameters.clone();
            parameters.extend(values.clone());
            self.plan(pipeline, nodes, &parameters, *size)?;
        }
        Ok(turns_nodes)
    }

    /// Draws a frame of `size` pixels. Does nothing without a pipeline, or if the
    /// size is empty, as for a minimized window.
    ///
    /// After an error, the same one is returned until the size, a switch or the
    /// pipeline changes.
    pub fn render(&mut self, size: [u32; 2]) -> Result<(), Vec<GraphError>> {
        if size.contains(&0) {
            return Ok(());
        }
        let Some(mut loaded) = self.loaded.take() else {
            return Ok(());
        };
        let result = self.draw(&mut loaded, size);
        loaded.failure = result.clone().err();
        self.loaded = Some(loaded);
        result
    }

    /// The last image drawn. It can move to another texture at each frame.
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    fn draw(&mut self, loaded: &mut Loaded, size: [u32; 2]) -> Result<(), Vec<GraphError>> {
        if loaded.outdated || loaded.size != size {
            loaded.outdated = false;
            loaded.size = size;
            self.update_plan(loaded)?;
        } else if let Some(failure) = &loaded.failure {
            return Err(failure.clone());
        }
        let commands = self.record(loaded)?;
        self.checked(|| self.queue.submit(commands))
            .map_err(|problem| vec![GraphError::global(problem)])?;
        let Loaded { plan, memory, .. } = &*loaded;
        let image = memory.image(plan, plan.output, self.frame);
        self.image = image.cloned();
        self.frame += 1;
        Ok(())
    }

    fn update_plan(&self, loaded: &mut Loaded) -> Result<(), Vec<GraphError>> {
        let Loaded {
            pipeline,
            nodes,
            parameters,
            size,
            ..
        } = loaded;
        let plan = self.plan(pipeline, nodes, parameters, *size)?;
        let memory = self.allocate(&plan, &loaded.memory)?;
        self.prepare(&plan, nodes)?;
        loaded.plan = plan;
        loaded.memory = memory;
        Ok(())
    }

    fn plan(
        &self,
        pipeline: &Pipeline,
        nodes: &BTreeMap<String, LoadedNode>,
        parameters: &BTreeMap<String, Value>,
        size: [u32; 2],
    ) -> Result<Plan, Vec<GraphError>> {
        let nodes = nodes.iter();
        let nodes: BTreeMap<String, NodeDesc> = nodes
            .map(|(name, node)| (name.clone(), node.desc.clone()))
            .collect();
        compile(pipeline, &nodes, parameters, &self.capabilities, size)
    }

    fn allocate(&self, plan: &Plan, old: &Memory) -> Result<Memory, Vec<GraphError>> {
        self.checked(|| Memory::new(&self.device, plan, old, self.frame))
            .map_err(|problem| vec![GraphError::global(problem)])
    }

    /// Prepares the passes that never were, or whose ports changed.
    fn prepare(
        &self,
        plan: &Plan,
        nodes: &mut BTreeMap<String, LoadedNode>,
    ) -> Result<(), Vec<GraphError>> {
        let mut errors = Vec::new();
        for step in &plan.steps {
            let formats = formats(plan, step);
            let pass = pass_mut(nodes, step);
            if pass.prepared.as_ref() == Some(&formats) {
                continue;
            }
            // Stays so if it fails, because the node may be half prepared.
            pass.prepared = None;
            let context = PrepareContext {
                device: &self.device,
                queue: &self.queue,
                inputs: &by_name(&formats.inputs),
                outputs: &by_name(&formats.outputs),
            };
            let result = self.checked(|| call(|| pass.node.prepare(&context)));
            let problem = match result {
                Err(problem) | Ok(Err(problem)) => problem,
                Ok(Ok(Err(error))) => Problem::Failed(error.to_string()),
                Ok(Ok(Ok(()))) => {
                    pass.prepared = Some(formats);
                    continue;
                }
            };
            errors.push(GraphError::on(&step.id.node, problem));
        }
        none_or(errors)
    }

    /// Records each step on its own, to know which one an error comes from.
    fn record(&self, loaded: &Loaded) -> Result<Vec<CommandBuffer>, Vec<GraphError>> {
        let mut commands = Vec::with_capacity(loaded.plan.steps.len());
        for step in &loaded.plan.steps {
            match self.checked(|| self.record_step(loaded, step)) {
                Ok(Ok(buffer)) => commands.push(buffer),
                Err(problem) | Ok(Err(problem)) => {
                    return Err(vec![GraphError::on(&step.id.node, problem)]);
                }
            }
        }
        Ok(commands)
    }

    fn record_step(&self, loaded: &Loaded, step: &Step) -> Result<CommandBuffer, Problem> {
        let Loaded { plan, memory, .. } = loaded;
        let input = |access| memory.input(plan, access, self.frame);
        let output = |access| memory.output(plan, access, self.frame);
        let empty = step.inputs.iter();
        let empty = empty.filter(|(_, access)| memory.is_empty(plan, *access, self.frame));
        let empty_inputs: Vec<_> = empty.map(|(name, _)| name.as_str()).collect();
        let node = &loaded.nodes[&step.id.node];
        let values = values(
            &loaded.pipeline.nodes[&step.id.node],
            &node.desc,
            &loaded.parameters,
        );
        let label = Some(step.id.node.as_str());
        let descriptor = CommandEncoderDescriptor { label };
        let mut encoder = self.device.create_command_encoder(&descriptor);
        let mut context = PassContext {
            device: &self.device,
            queue: &self.queue,
            encoder: &mut encoder,
            inputs: &ports(&step.inputs, input),
            outputs: &ports(&step.outputs, output),
            empty_inputs: &empty_inputs,
            values: &values,
            iteration: step.id.iteration,
        };
        let pass = &node.passes[step.id.iteration as usize];
        call(|| pass.node.record(&mut context))?;
        Ok(encoder.finish())
    }

    /// Runs code that uses the GPU. By default, wgpu would panic on a mistake.
    fn checked<R>(&self, run: impl FnOnce() -> R) -> Result<R, Problem> {
        let scope = |filter| self.device.push_error_scope(filter);
        let scopes = [
            ErrorFilter::Internal,
            ErrorFilter::OutOfMemory,
            ErrorFilter::Validation,
        ]
        .map(scope);
        let result = run();
        // Scopes must be closed in the reverse order.
        let errors = scopes.into_iter().rev();
        let errors = errors.map(|scope| pollster::block_on(scope.pop()));
        match errors.flatten().last() {
            Some(error) => Err(Problem::Failed(error.to_string())),
            None => Ok(result),
        }
    }
}

fn pass_mut<'a>(nodes: &'a mut BTreeMap<String, LoadedNode>, step: &Step) -> &'a mut LoadedPass {
    let node = nodes.get_mut(&step.id.node);
    let node = node.expect("a plan only has nodes of its pipeline");
    &mut node.passes[step.id.iteration as usize]
}

fn formats(plan: &Plan, step: &Step) -> Formats {
    let format = |access: Access| match plan.resources[access.resource].desc {
        ResourceDesc::Texture(texture) => PortFormat::Texture(texture.format),
        ResourceDesc::Buffer(_) => PortFormat::Buffer,
    };
    let formats = |ports: &[(String, Access)]| {
        let ports = ports.iter();
        ports
            .map(|(name, it)| (name.clone(), format(*it)))
            .collect()
    };
    Formats {
        inputs: formats(&step.inputs),
        outputs: formats(&step.outputs),
    }
}

fn by_name(ports: &[(String, PortFormat)]) -> Vec<(&str, PortFormat)> {
    let ports = ports.iter();
    ports.map(|(name, it)| (name.as_str(), *it)).collect()
}

fn ports<T>(ports: &[(String, Access)], get: impl Fn(Access) -> T) -> Vec<(&str, T)> {
    let ports = ports.iter();
    ports.map(|(name, it)| (name.as_str(), get(*it))).collect()
}

/// The current value of everything a node declared.
fn values<'a>(
    node: &'a PipelineNode,
    desc: &'a NodeDesc,
    parameters: &'a BTreeMap<String, Value>,
) -> Vec<(&'a str, &'a Value)> {
    let ports = desc.values.iter();
    ports
        .map(|port| {
            let value = match node.values.get(&port.name) {
                Some(ValueSource::Constant(value)) => value,
                Some(ValueSource::Parameter { parameter }) => &parameters[parameter],
                None => &port.default,
            };
            (port.name.as_str(), value)
        })
        .collect()
}

/// Checks that a parameter exists and that everything that reads it accepts the
/// value.
fn check_parameter(
    pipeline: &Pipeline,
    nodes: &BTreeMap<String, LoadedNode>,
    parameter: &str,
    value: &Value,
) -> Result<(), Problem> {
    let Some(default) = pipeline.parameters.get(parameter) else {
        return Err(Problem::UnknownParameter(parameter.to_owned()));
    };
    let accepted = pipeline.nodes.iter().all(|(name, node)| {
        let mut values = node.values.iter();
        values.all(|(port, source)| match source {
            ValueSource::Parameter { parameter: read } if read == parameter => {
                let port = nodes[name].desc.value(port);
                port.is_none_or(|port| port.kind.accepts(value))
            }
            _ => true,
        })
    });
    if accepted && has_same_shape(default, value) {
        return Ok(());
    }
    Err(Problem::WrongValue {
        name: parameter.to_owned(),
        value: value.clone(),
    })
}

fn has_same_shape(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Bool(_), Value::Bool(_)) | (Value::Number(_), Value::Number(_)) => true,
        (Value::Vector(a), Value::Vector(b)) => a.len() == b.len(),
        _ => false,
    }
}
