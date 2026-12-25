use crate::error::{GraphError, Problem, none_or};
use crate::graph::{Access, Capabilities, Plan, ResourceDesc, Step, compile};
use crate::memory::{Image, Memory};
use crate::nodes::{Formats, LoadedNode, LoadedPass, call, create_nodes};
use crate::passes::by_node;
use crate::scene;
use crate::timer::{Round, Timer};
use engine_api::ecs::{Definition, World};
use engine_api::{Extensions, ResourceMap};
use render_api::wgpu::{
    Adapter, CommandBuffer, CommandEncoderDescriptor, Device, ErrorFilter, Queue,
};
use render_api::{
    DrawCounts, ExtractContext, FrameStats, NodeDesc, PassContext, PassStats, Pipeline,
    PipelineNode, PortFormat, PrepareContext, RenderInputs, SceneCounts, Sending, ShaderSource,
    Value, ValueSource, Viewpoint,
};
use std::collections::BTreeMap;

/// For [`Renderer::sending_limit`], while the user looks: about the time of an image on a slow
/// card.
pub const SMOOTH_SENDING: u64 = 16 << 20;

/// Draws frames with a pipeline that can be replaced at any time.
///
/// When something is wrong, in a new pipeline or while drawing, the last good image
/// stays available.
pub struct Renderer {
    /// Where to look from. `None` for the camera of the scene. A renderer keeps what it
    /// draws from one frame to the next, so two views need two renderers.
    pub viewpoint: Option<Viewpoint>,
    /// What extractors can read about this view.
    pub settings: ResourceMap,
    /// How much of the scene to send for each image, in bytes. What is new then comes over
    /// several images, see [`is_waiting`](Self::is_waiting). `None` to send it all at once.
    pub sending_limit: Option<u64>,
    adapter: Adapter,
    device: Device,
    queue: Queue,
    capabilities: Capabilities,
    loaded: Option<Loaded>,
    /// Parameters changed since the start. They are kept when the pipeline is
    /// loaded again.
    changed: BTreeMap<String, Value>,
    /// Data of the scene, kept from one frame to the next.
    inputs: RenderInputs,
    is_waiting: bool,
    /// The last update of the scene failed.
    has_failed: bool,
    /// Number of frames drawn.
    frame: u64,
    image: Option<Image>,
    stats: FrameStats,
    timer: Option<Timer>,
}

struct Loaded {
    pipeline: Pipeline,
    nodes: BTreeMap<String, LoadedNode>,
    /// Current value of every parameter.
    parameters: BTreeMap<String, Value>,
    layout: Layout,
    /// Size asked for the last frame.
    size: [u32; 2],
    /// Something else than the size changed since the layout was made.
    outdated: bool,
    /// Why drawing stopped. Trying again every frame would fail in the same way.
    failure: Option<Vec<GraphError>>,
}

/// The commands of a step, and what they draw.
type Recorded = (CommandBuffer, DrawCounts);

/// The passes to run and the memory they use, for an image of a given size.
struct Layout {
    size: [u32; 2],
    plan: Plan,
    memory: Memory,
}

impl Renderer {
    /// `device` must have been opened from `adapter`.
    pub fn new(adapter: &Adapter, device: Device, queue: Queue) -> Self {
        Self {
            viewpoint: None,
            settings: ResourceMap::default(),
            sending_limit: None,
            is_waiting: false,
            has_failed: false,
            capabilities: Capabilities::new(adapter, &device),
            adapter: adapter.clone(),
            device,
            queue,
            loaded: None,
            changed: BTreeMap::new(),
            inputs: RenderInputs::default(),
            frame: 0,
            image: None,
            stats: FrameStats::default(),
            timer: None,
        }
    }

    /// Measures the time of the passes from now on, if the card can.
    pub fn measure_time(&mut self) {
        self.timer = Timer::new(&self.adapter, &self.device, &self.queue);
    }

    /// Whether the last image lacks a part of the scene, which comes with the next ones.
    pub fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    /// What the last frame cost, empty if it could not be drawn.
    pub fn stats(&self) -> &FrameStats {
        &self.stats
    }

    /// Replaces the pipeline. Everything that can fail is tried now, for an image of
    /// `size` pixels, except the nodes that are off. If something does, the previous
    /// pipeline stays in use.
    ///
    /// Must be called again when a plugin that provides nodes is reloaded.
    pub fn load(
        &mut self,
        pipeline: Pipeline,
        world: &World,
        shaders: &dyn ShaderSource,
        size: [u32; 2],
    ) -> Result<(), Vec<GraphError>> {
        let nothing = Extensions::default();
        let extensions = world.resource::<Extensions>();
        let extensions = extensions.as_deref().unwrap_or(&nothing);
        let mut nodes = create_nodes(&pipeline, extensions, shaders, &self.capabilities)?;
        let mut parameters = pipeline.parameters.clone();
        for (name, value) in &self.changed {
            if check_parameter(&pipeline, &nodes, name, value).is_ok() {
                parameters.insert(name.clone(), value.clone());
            }
        }
        let nothing = Memory::default();
        let old = self.loaded.as_ref();
        let old = old.map_or(&nothing, |old| &old.layout.memory);
        let mut layout = self.layout(&pipeline, &mut nodes, &parameters, size, old);
        if layout.is_err() {
            // The switches may have been turned for another pipeline.
            for switch in switches(&pipeline) {
                let default = pipeline.parameters.get(switch).cloned();
                parameters.extend(default.map(|value| (switch.clone(), value)));
            }
            layout = self.layout(&pipeline, &mut nodes, &parameters, size, old);
        }
        let loaded = Loaded {
            layout: layout?,
            pipeline,
            nodes,
            parameters,
            size,
            outdated: false,
            failure: None,
        };
        self.extract(&loaded, world)?;
        // Not submitted: this only checks that every node can draw.
        self.record(&loaded, None)?;
        let needed: Vec<_> = scene_needs(&loaded).map(|(_, need)| need.name).collect();
        self.inputs.retain(|id| needed.contains(&id));
        self.loaded = Some(loaded);
        Ok(())
    }

    /// Changes parameters of the pipeline from the next frame. If it cannot work with
    /// them, for example because a node that is turned off is needed, none changes.
    pub fn set_parameters<'a>(
        &mut self,
        world: &World,
        values: impl IntoIterator<Item = (&'a str, Value)>,
    ) -> Result<(), Vec<GraphError>> {
        let values = values.into_iter();
        let values: BTreeMap<_, _> = values.map(|(name, it)| (name.to_owned(), it)).collect();
        let Some(mut loaded) = self.loaded.take() else {
            let unknown = values.into_keys().map(Problem::UnknownParameter);
            return none_or(unknown.map(GraphError::global).collect());
        };
        let result = self.change(&mut loaded, world, &values);
        self.loaded = Some(loaded);
        result.map(|()| self.changed.extend(values))
    }

    fn change(
        &mut self,
        loaded: &mut Loaded,
        world: &World,
        values: &BTreeMap<String, Value>,
    ) -> Result<(), Vec<GraphError>> {
        let checks = values.iter();
        let checks =
            checks.map(|(name, it)| check_parameter(&loaded.pipeline, &loaded.nodes, name, it));
        let problems = checks.filter_map(Result::err);
        none_or(problems.map(GraphError::global).collect())?;
        let is_new =
            |name| values.contains_key(name) && values.get(name) != loaded.parameters.get(name);
        let turns_nodes = switches(&loaded.pipeline).any(is_new);
        let mut parameters = loaded.parameters.clone();
        parameters.extend(values.clone());
        let old = std::mem::replace(&mut loaded.parameters, parameters);
        if !turns_nodes {
            return Ok(());
        }
        let result = self.try_layout(loaded, world);
        if result.is_err() {
            loaded.parameters = old;
        }
        // If it failed, some nodes may be prepared for ports they will not have.
        loaded.outdated = true;
        result
    }

    /// Makes the layout again after a change, and checks that every node can draw.
    /// The size is the last one that worked, because the current one may be the
    /// problem.
    fn try_layout(&mut self, loaded: &mut Loaded, world: &World) -> Result<(), Vec<GraphError>> {
        let layout = self.updated_layout(loaded, loaded.layout.size)?;
        let old = std::mem::replace(&mut loaded.layout, layout);
        let result = self.extract(loaded, world);
        let result = result.and_then(|_| self.record(loaded, None));
        if result.is_err() {
            loaded.layout = old;
        }
        result.map(drop)
    }

    /// Draws `world` in an image of `size` pixels. Does nothing without a pipeline, or
    /// if the size is empty, as for a minimized window.
    ///
    /// If a pass fails, the same error is returned until the size, a switch or the
    /// pipeline changes. Errors about the data of the scene go away with their cause.
    pub fn render(&mut self, world: &World, size: [u32; 2]) -> Result<(), Vec<GraphError>> {
        self.stats = FrameStats::default();
        self.is_waiting = false;
        if size.contains(&0) {
            return Ok(());
        }
        let Some(mut loaded) = self.loaded.take() else {
            return Ok(());
        };
        if loaded.outdated || loaded.size != size {
            self.change_layout(&mut loaded, size);
        }
        let result = match &loaded.failure {
            Some(failure) => Err(failure.clone()),
            None => self.extract(&loaded, world).and_then(|counts| {
                let drawn = self.draw(&loaded, counts);
                loaded.failure = drawn.clone().err();
                drawn
            }),
        };
        self.loaded = Some(loaded);
        result
    }

    /// The last image drawn. It can move to another texture at each frame.
    pub fn image(&self) -> Option<&Image> {
        self.image.as_ref()
    }

    fn change_layout(&self, loaded: &mut Loaded, size: [u32; 2]) {
        loaded.outdated = false;
        loaded.size = size;
        loaded.failure = match self.updated_layout(loaded, size) {
            Ok(layout) => {
                loaded.layout = layout;
                None
            }
            Err(errors) => Some(errors),
        };
    }

    /// `scene` has what the extractors counted.
    fn draw(&mut self, loaded: &Loaded, scene: SceneCounts) -> Result<(), Vec<GraphError>> {
        let nodes = loaded.layout.plan.steps.iter();
        let nodes = nodes.map(|step| step.id.node.clone()).collect();
        let round = self.measure(|timer| timer.start(nodes)).flatten();
        let recorded = self.record(loaded, round.as_ref())?;
        let (commands, counts): (Vec<_>, Vec<_>) = recorded.into_iter().unzip();
        let last = round.as_ref();
        let last = last.and_then(|round| self.measure(|timer| timer.commands(round)));
        self.checked(|| self.queue.submit(commands.into_iter().chain(last)))
            .map_err(|problem| vec![GraphError::global(problem)])?;
        if let Some(round) = round {
            self.measure(|timer| timer.finish(round));
        }
        self.stats = FrameStats {
            passes: self.pass_stats(loaded, &counts),
            scene,
            memory: loaded.layout.memory.size(),
        };
        let Layout { plan, memory, .. } = &loaded.layout;
        let image = memory.image(plan, plan.output, self.frame);
        self.image = image.cloned();
        self.frame += 1;
        Ok(())
    }

    /// Uses the timer, if there is one. After a problem there is none, because the scene can
    /// be drawn without it.
    fn measure<R>(&mut self, run: impl FnOnce(&mut Timer) -> R) -> Option<R> {
        let mut timer = self.timer.take()?;
        let result = self.checked(|| run(&mut timer)).ok()?;
        self.timer = Some(timer);
        Some(result)
    }

    /// `counts` has what each step drew.
    fn pass_stats(&self, loaded: &Loaded, counts: &[DrawCounts]) -> Vec<PassStats> {
        let steps = loaded.layout.plan.steps.iter();
        let nodes = steps.map(|step| step.id.node.as_str());
        let mut passes = by_node(nodes.zip(counts));
        for pass in &mut passes {
            let timer = self.timer.as_ref();
            pass.time = timer.and_then(|timer| timer.time(&pass.node));
        }
        passes
    }

    /// Updates the data of the scene that the passes read. Returns what the user can know
    /// about it.
    fn extract(&mut self, loaded: &Loaded, world: &World) -> Result<SceneCounts, Vec<GraphError>> {
        let mut inputs = std::mem::take(&mut self.inputs);
        let mut counts = SceneCounts::default();
        // After a failure, showing the scene again bit by bit would hide the last good image.
        let limit = self.sending_limit.filter(|_| !self.has_failed);
        let mut sending = Sending::new(limit);
        let mut context = ExtractContext {
            world,
            device: &self.device,
            queue: &self.queue,
            size: loaded.layout.size,
            viewpoint: self.viewpoint,
            settings: &self.settings,
            inputs: &mut inputs,
            sending: &mut sending,
            counts: &mut counts,
        };
        let result = self.checked(|| scene::extract(scene_needs(loaded), &mut context));
        self.has_failed = !matches!(result, Ok(Ok(_)));
        self.is_waiting = sending.is_waiting() && !self.has_failed;
        // What the card refused is not kept: extractors believe that they sent it.
        let result = result.map_err(|problem| vec![GraphError::global(problem)])?;
        self.inputs = inputs;
        result?;
        Ok(counts)
    }

    fn updated_layout(
        &self,
        loaded: &mut Loaded,
        size: [u32; 2],
    ) -> Result<Layout, Vec<GraphError>> {
        let Loaded {
            pipeline,
            nodes,
            parameters,
            layout,
            ..
        } = loaded;
        self.layout(pipeline, nodes, parameters, size, &layout.memory)
    }

    /// Plans the passes, allocates their memory and prepares their nodes.
    fn layout(
        &self,
        pipeline: &Pipeline,
        nodes: &mut BTreeMap<String, LoadedNode>,
        parameters: &BTreeMap<String, Value>,
        size: [u32; 2],
        old: &Memory,
    ) -> Result<Layout, Vec<GraphError>> {
        let plan = self.plan(pipeline, nodes, parameters, size)?;
        let memory = self.allocate(&plan, old)?;
        self.prepare(&plan, nodes)?;
        Ok(Layout { size, plan, memory })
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
    fn record(
        &self,
        loaded: &Loaded,
        round: Option<&Round>,
    ) -> Result<Vec<Recorded>, Vec<GraphError>> {
        let mut commands = Vec::with_capacity(loaded.layout.plan.steps.len());
        for (index, step) in loaded.layout.plan.steps.iter().enumerate() {
            let round = round.map(|round| (round, index));
            match self.checked(|| self.record_step(loaded, step, round)) {
                Ok(Ok(buffer)) => commands.push(buffer),
                Err(problem) | Ok(Err(problem)) => {
                    return Err(vec![GraphError::on(&step.id.node, problem)]);
                }
            }
        }
        Ok(commands)
    }

    /// `round` comes with the place of the step in it.
    fn record_step(
        &self,
        loaded: &Loaded,
        step: &Step,
        round: Option<(&Round, usize)>,
    ) -> Result<Recorded, Problem> {
        let Layout { plan, memory, .. } = &loaded.layout;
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
        if let Some((round, index)) = round {
            round.enter(&mut encoder, index);
        }
        let counts = DrawCounts::default();
        let mut context = PassContext {
            device: &self.device,
            queue: &self.queue,
            encoder: &mut encoder,
            inputs: &ports(&step.inputs, input),
            outputs: &ports(&step.outputs, output),
            empty_inputs: &empty_inputs,
            values: &values,
            scene: &self.inputs,
            counts: &counts,
            iteration: step.id.iteration,
        };
        let pass = &node.passes[step.id.iteration as usize];
        call(|| pass.node.record(&mut context))?;
        if let Some((round, index)) = round {
            round.leave(&mut encoder, index);
        }
        Ok((encoder.finish(), counts))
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

/// What the passes read in the scene, with the name of their node.
fn scene_needs(loaded: &Loaded) -> impl Iterator<Item = (&str, Definition)> {
    let steps = loaded.layout.plan.steps.iter();
    steps.flat_map(|step| {
        let node = step.id.node.as_str();
        let needs = loaded.nodes[node].desc.scene.iter();
        needs.map(move |need| (node, *need))
    })
}

/// Parameters that turn nodes on and off.
fn switches(pipeline: &Pipeline) -> impl Iterator<Item = &String> {
    let nodes = pipeline.nodes.values();
    nodes.filter_map(|node| node.when.as_ref())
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
