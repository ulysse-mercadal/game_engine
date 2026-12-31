//! Draws the scene for the panels that show it.

use crate::panels::Panels;
use crate::party::RunningParty;
use editor_api::egui::TextureId;
use editor_api::{StageRequest, View, ViewRequest, ViewStats};
use egui_wgpu::RenderState;
use engine_api::ecs::{Moment, World, catch_panic};
use engine_api::{Assets, Extensions};
use render::{GraphError, Presenter, Problem, Readback, Renderer, SMOOTH_SENDING, ShaderFolder};
use render_api::wgpu::{
    Device, Extent3d, FilterMode, Texture, TextureDescriptor, TextureDimension, TextureFormat,
    TextureUsages, TextureViewDescriptor,
};
use render_api::{Extractors, Pipeline, PipelineError, RenderNodes};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// egui reads the colors of a texture as they are stored, and expects them to be ready
/// for the screen.
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

const MEMORY_PERIOD: Duration = Duration::from_secs(1);
/// How long a pipeline that was refused is left alone, since each try makes everything again.
const RETRY_PERIOD: Duration = Duration::from_millis(500);

/// One renderer for each panel that shows the scene.
pub struct Views {
    gpu: RenderState,
    /// The one of the project.
    pipeline: Arc<Pipeline>,
    shaders: ShaderFolder,
    presenter: Presenter,
    drawn: HashMap<&'static str, DrawnView>,
    stages: HashMap<StageName, Stage>,
    /// Draws what is not in the scene, such as the pictures of models.
    apart: Option<DrawnView>,
    is_waiting: bool,
    next_try: Option<Duration>,
    stats: Vec<ViewStats>,
    memory: MemoryCheck,
}

/// The id of a panel, then the name of the stage in it.
type StageName = (&'static str, &'static str);

/// A small world that a panel shows.
struct Stage {
    world: World,
    plugins: Option<[u64; 2]>,
    drawn: DrawnView,
}

/// The driver lists everything to tell how much memory is used, which is too slow for each
/// frame.
#[derive(Default)]
struct MemoryCheck {
    done: Option<Instant>,
    used: Option<u64>,
}

struct DrawnView {
    renderer: Renderer,
    /// The world of the last image.
    source: Option<Moment>,
    /// What the pipeline was loaded with.
    loaded: Option<Loaded>,
    /// Why the pipeline could not be loaded.
    refused: Vec<GraphError>,
    /// When the pipeline was last refused, if the scene may be why.
    refused_at: Option<Instant>,
    /// The time left before a refused pipeline is tried again. `None` if it just was.
    next_try: Option<Duration>,
    shown: Option<Shown>,
}

#[derive(Clone, PartialEq)]
struct Loaded {
    /// The one of the view, then those that are drawn over it.
    pipelines: Vec<Arc<Pipeline>>,
    /// Versions of the plugins that draw.
    plugins: Option<[u64; 2]>,
    /// Of the shaders, see [`Assets::files_revision`].
    files: Option<u64>,
    size: [u32; 2],
}

/// What egui shows.
struct Shown {
    texture: Texture,
    id: TextureId,
}

impl Views {
    /// Views that nothing was drawn in yet.
    ///
    /// # Arguments
    ///
    /// * `gpu` - The graphics card.
    /// * `pipeline` - The pipeline of the project.
    /// * `shaders` - Where its shaders are.
    pub fn new(gpu: RenderState, pipeline: Pipeline, shaders: ShaderFolder) -> Self {
        Self {
            presenter: Presenter::new(&gpu.device, FORMAT),
            gpu,
            pipeline: Arc::new(pipeline),
            shaders,
            drawn: HashMap::new(),
            stages: HashMap::new(),
            apart: None,
            is_waiting: false,
            next_try: None,
            stats: Vec::new(),
            memory: MemoryCheck::default(),
        }
    }

    /// Draws what the panels asked for. To call before egui draws the window. Returns
    /// the errors that were not there the last time.
    ///
    /// A panel that is too small to show anything is not drawn.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene.
    /// * `party` - The games of the players.
    /// * `panels` - The panels.
    pub fn draw(
        &mut self,
        world: &World,
        party: &RunningParty,
        panels: &mut Panels,
    ) -> Vec<String> {
        self.forget_missing(panels);
        self.stats.clear();
        self.is_waiting = false;
        self.next_try = None;
        let mut new = Vec::new();
        for panel in panels.iter_mut() {
            let request = panel.view.take_request();
            let request = request.filter(|request| !request.size.contains(&0));
            let shown = request.and_then(|request| {
                let world = match request.game {
                    Some(game) => party.engine(game)?.world(),
                    None => world,
                };
                Some((request, world))
            });
            if let Some((request, world)) = shown {
                let old = panel.view.errors().to_vec();
                self.draw_one(panel.id, request, world, &mut panel.view);
                self.add_stats(panel.id, &panel.title);
                let errors = panel.view.errors().iter();
                new.extend(errors.filter(|error| !old.contains(error)).cloned());
            }
            new.extend(self.draw_stages(panel.id, world, &mut panel.view));
        }
        new
    }

    /// Whether the last call to [`draw`](Self::draw) left out a part of the scene, which comes
    /// with the next ones.
    pub fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    /// When to draw again to try the pipelines that the last call to [`draw`](Self::draw) left
    /// refused, since the scene may be fixed. `None` if there is none.
    pub fn next_try(&self) -> Option<Duration> {
        self.next_try
    }

    /// Keeps what the last image of a panel took, if one was drawn.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    /// * `title` - The title of the panel.
    fn add_stats(&mut self, panel: &str, title: &str) {
        let drawn = self.drawn.get(panel);
        let frame = drawn.map(|drawn| drawn.renderer.stats().clone());
        let frame = frame.filter(|frame| !frame.passes.is_empty());
        self.stats.extend(frame.map(|frame| ViewStats {
            title: title.to_owned(),
            frame,
        }));
    }

    /// What the last call to [`draw`](Self::draw) cost, for each panel that it drew.
    pub fn take_stats(&mut self) -> Vec<ViewStats> {
        std::mem::take(&mut self.stats)
    }

    /// Memory of the card that is used, in bytes, checked from time to time.
    pub fn card_memory(&mut self) -> Option<u64> {
        let is_recent = |done: Instant| done.elapsed() < MEMORY_PERIOD;
        if !self.memory.done.is_some_and(is_recent) {
            let report = self.gpu.device.generate_allocator_report();
            self.memory = MemoryCheck {
                done: Some(Instant::now()),
                used: report.map(|report| report.total_allocated_bytes),
            };
        }
        self.memory.used
    }

    /// Draws the image of a panel.
    ///
    /// What draws has things of a single world. For another one, it starts again, but
    /// the panel keeps the same texture.
    ///
    /// # Arguments
    ///
    /// * `id` - The id of the panel.
    /// * `request` - What it asked for.
    /// * `world` - The scene to draw.
    /// * `view` - What the panel shows.
    fn draw_one(&mut self, id: &'static str, request: ViewRequest, world: &World, view: &mut View) {
        let drawn = self
            .drawn
            .entry(id)
            .or_insert_with(|| DrawnView::for_panel(&self.gpu));
        if drawn.source.is_some_and(|source| !world.knows(source)) {
            let shown = drawn.shown.take();
            *drawn = DrawnView::for_panel(&self.gpu);
            drawn.shown = shown;
        }
        drawn.source = Some(world.moment());
        if view.take_restart() {
            drawn.loaded = None;
        }
        let errors = drawn.draw(
            request,
            &self.pipeline,
            world,
            files_of(world),
            &self.shaders,
        );
        self.is_waiting |= drawn.renderer.is_waiting();
        self.next_try = earliest(self.next_try, drawn.next_try);
        drawn.show(&self.gpu, &self.presenter);
        view.finish(drawn.shown.as_ref().map(|shown| shown.id), errors);
    }

    /// Draws the small worlds that a panel asked for, and frees those that it does not show anymore. Returns
    /// the errors that were not there the last time.
    ///
    /// # Arguments
    ///
    /// * `panel` - The id of the panel.
    /// * `scene` - The scene, for its plugins that draw.
    /// * `view` - What the panel shows.
    fn draw_stages(&mut self, panel: &'static str, scene: &World, view: &mut View) -> Vec<String> {
        let mut requests = view.take_stages();
        requests.retain(|request| !request.view.size.contains(&0));
        let is_asked = |name| requests.iter().any(|request| request.name == name);
        let gone = self
            .stages
            .extract_if(|(of, name), _| *of == panel && !is_asked(*name));
        let gone = gone.filter_map(|(_, stage)| stage.drawn.shown).collect();
        self.free(gone);
        let new = requests.into_iter().flat_map(|request| {
            let name = request.name;
            let (texture, errors) = self.draw_stage((panel, name), request, scene);
            view.finish_stage(name, texture, errors)
        });
        new.collect()
    }

    /// Draws a small world. Returns its image, and what went wrong.
    ///
    /// # Arguments
    ///
    /// * `name` - The panel and the name of the stage.
    /// * `request` - What to draw.
    /// * `scene` - The scene, for its plugins that draw.
    fn draw_stage(
        &mut self,
        name: StageName,
        request: StageRequest,
        scene: &World,
    ) -> (Option<TextureId>, Vec<String>) {
        let mut stage = self.stages.remove(&name);
        let plugins = plugins_of(scene);
        if stage.as_ref().is_none_or(|stage| stage.plugins != plugins) {
            let shown = stage.and_then(|stage| stage.drawn.shown);
            stage = Some(Stage::new(&self.gpu, scene, shown));
        }
        let Some(mut stage) = stage else {
            return (None, Vec::new());
        };
        let StageRequest {
            mut view, prepare, ..
        } = request;
        let prepared = catch_panic(|| prepare(&mut stage.world, &mut view.settings));
        let errors = match prepared {
            Ok(()) => {
                let files = files_of(scene);
                let drawn = &mut stage.drawn;
                let errors = drawn.draw(view, &self.pipeline, &stage.world, files, &self.shaders);
                drawn.show(&self.gpu, &self.presenter);
                self.next_try = earliest(self.next_try, drawn.next_try);
                errors
            }
            Err(error) => {
                stage.plugins = None;
                vec![error]
            }
        };
        let texture = stage.drawn.shown.as_ref().map(|shown| shown.id);
        self.stages.insert(name, stage);
        (texture, errors)
    }

    /// The pipeline of the project, as it is used.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be written as a text.
    pub fn pipeline_text(&self) -> Result<String, PipelineError> {
        self.pipeline.to_text()
    }

    /// Draws a world that has nothing but what is put there for it.
    ///
    /// What fails with a world is not refused for the next ones.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, for its plugins that draw.
    /// * `fill` - Puts what to show in the empty world.
    /// * `side` - The width and the height of the picture, in pixels.
    ///
    /// # Errors
    ///
    /// Fails if the pipeline is refused, if there is a panic, or if nothing is drawn.
    pub fn draw_apart(
        &mut self,
        world: &World,
        fill: impl FnOnce(&mut World),
        side: u32,
    ) -> Result<Readback, String> {
        let result = self.try_draw_apart(world, fill, side);
        if result.is_err() {
            self.free_apart();
        }
        result
    }

    /// Frees what [`draw_apart`](Self::draw_apart) keeps for the next world.
    pub fn free_apart(&mut self) {
        self.apart = None;
    }

    /// The same, but what was loaded stays after a failure.
    ///
    /// # Arguments
    ///
    /// * `world` - The scene, for its plugins that draw.
    /// * `fill` - Puts what to show in the empty world.
    /// * `side` - The width and the height of the picture, in pixels.
    fn try_draw_apart(
        &mut self,
        world: &World,
        fill: impl FnOnce(&mut World),
        side: u32,
    ) -> Result<Readback, String> {
        let mut apart = empty_world(world);
        catch_panic(|| fill(&mut apart))?;
        let RenderState { device, queue, .. } = &self.gpu;
        let drawn = self.apart.get_or_insert_with(|| DrawnView::of(&self.gpu));
        let size = [side; 2];
        let pipelines = vec![self.pipeline.clone()];
        drawn.load(pipelines, &apart, files_of(world), &self.shaders, size);
        if !drawn.refused.is_empty() {
            return Err(join(&drawn.refused));
        }
        let rendered = drawn.renderer.render(&apart, size);
        rendered.map_err(|errors| join(&errors))?;
        let image = drawn.renderer.image().ok_or("there is no image")?;
        let target = create_target(device, image.texture.size());
        let view = target.create_view(&TextureViewDescriptor::default());
        self.presenter.copy(device, queue, &image.view, &view);
        Readback::start(device, queue, &target).map_err(|error| error.to_string())
    }

    /// Forgets the images of the panels that are gone.
    ///
    /// # Arguments
    ///
    /// * `panels` - The panels.
    fn forget_missing(&mut self, panels: &Panels) {
        let is_gone = |id: &str| !panels.iter().any(|panel| panel.id == id);
        let views = self.drawn.extract_if(|id, _| is_gone(id));
        let stages = self.stages.extract_if(|(id, _), _| is_gone(id));
        let gone = views.map(|(_, view)| view);
        let gone = gone.chain(stages.map(|(_, stage)| stage.drawn));
        let gone = gone.filter_map(|view| view.shown).collect();
        self.free(gone);
    }

    /// Gives back textures that egui does not show anymore.
    ///
    /// # Arguments
    ///
    /// * `gone` - The textures.
    fn free(&self, gone: Vec<Shown>) {
        for shown in gone {
            self.gpu.renderer.write().free_texture(&shown.id);
        }
    }
}

impl Stage {
    /// An empty world.
    ///
    /// # Arguments
    ///
    /// * `gpu` - The graphics card.
    /// * `scene` - The scene, for its plugins that draw.
    /// * `shown` - The texture of the stage that it replaces, if there is one.
    fn new(gpu: &RenderState, scene: &World, shown: Option<Shown>) -> Self {
        Self {
            world: empty_world(scene),
            plugins: plugins_of(scene),
            drawn: DrawnView {
                shown,
                ..DrawnView::of(gpu)
            },
        }
    }
}

impl DrawnView {
    /// What draws, without anything yet.
    ///
    /// # Arguments
    ///
    /// * `gpu` - The graphics card.
    fn of(gpu: &RenderState) -> Self {
        let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
        Self {
            renderer: Renderer::new(&gpu.adapter, device, queue),
            source: None,
            loaded: None,
            refused: Vec::new(),
            refused_at: None,
            next_try: None,
            shown: None,
        }
    }

    /// For a panel, whose image must stay smooth. It measures the time of its passes.
    ///
    /// # Arguments
    ///
    /// * `gpu` - The graphics card.
    fn for_panel(gpu: &RenderState) -> Self {
        let mut drawn = Self::of(gpu);
        drawn.renderer.sending_limit = Some(SMOOTH_SENDING);
        drawn.renderer.measure_time();
        drawn
    }

    /// Draws a world as a panel asked. Returns what went wrong.
    ///
    /// # Arguments
    ///
    /// * `request` - What the panel asked for.
    /// * `project` - The pipeline of the project, for a request without one.
    /// * `world` - The world.
    /// * `files` - What changes with the files.
    /// * `shaders` - Where the shaders are.
    fn draw(
        &mut self,
        request: ViewRequest,
        project: &Arc<Pipeline>,
        world: &World,
        files: Option<u64>,
        shaders: &ShaderFolder,
    ) -> Vec<String> {
        let size = request.size;
        self.renderer.viewpoint = request.viewpoint;
        self.renderer.settings = request.settings;
        let pipeline = request.pipeline.unwrap_or_else(|| project.clone());
        let pipelines = std::iter::once(pipeline).chain(request.overlays);
        self.load(pipelines.collect(), world, files, shaders, size);
        let result = self.renderer.render(world, size);
        let errors = self.refused.iter().cloned();
        let errors = errors.chain(result.err().unwrap_or_default());
        errors.map(|error| error.to_string()).collect()
    }

    /// Loads the pipelines when they change, and each time a plugin that draws is
    /// reloaded or files change. If they were refused, another size may be fine. If it was for
    /// the scene, it may be fine later, so they are tried again from time to time.
    ///
    /// # Arguments
    ///
    /// * `pipelines` - The pipeline, then those that draw over it.
    /// * `world` - The scene to draw.
    /// * `files` - What changes with the files.
    /// * `shaders` - Where the shaders are.
    /// * `size` - The width and the height, in pixels.
    fn load(
        &mut self,
        pipelines: Vec<Arc<Pipeline>>,
        world: &World,
        files: Option<u64>,
        shaders: &ShaderFolder,
        size: [u32; 2],
    ) {
        let new = Loaded {
            pipelines,
            plugins: plugins_of(world),
            files,
            size,
        };
        let is_done = |old: &Loaded| {
            let is_same_size = old.size == size || self.refused.is_empty();
            let is_same_code = (old.plugins, old.files) == (new.plugins, new.files);
            is_same_size && is_same_code && old.pipelines == new.pipelines
        };
        let left = |at: Instant| RETRY_PERIOD.saturating_sub(at.elapsed());
        self.next_try = self.refused_at.map(left);
        let is_late = self.next_try.is_some_and(|left| left.is_zero());
        if !is_late && self.loaded.as_ref().is_some_and(is_done) {
            return;
        }
        self.next_try = None;
        let mut can_scene_fix = false;
        let result = stack(&new.pipelines).and_then(|pipeline| {
            let result = self.renderer.load(pipeline, world, shaders, size);
            can_scene_fix = self.renderer.is_refused_for_scene();
            result
        });
        self.refused = result.err().unwrap_or_default();
        self.refused_at = can_scene_fix.then(Instant::now);
        self.loaded = Some(new);
    }

    /// Copies the last image to a texture for egui.
    ///
    /// # Arguments
    ///
    /// * `gpu` - The graphics card.
    /// * `presenter` - What copies images.
    fn show(&mut self, gpu: &RenderState, presenter: &Presenter) {
        let Some(image) = self.renderer.image() else {
            return;
        };
        let size = image.texture.size();
        let fits = |shown: &Shown| shown.texture.size() == size;
        if !self.shown.as_ref().is_some_and(fits) {
            let texture = create_target(&gpu.device, size);
            let id = self.shown.as_ref().map(|shown| shown.id);
            let id = register(gpu, &texture, id);
            self.shown = Some(Shown { texture, id });
        }
        if let Some(shown) = &self.shown {
            let target = shown.texture.create_view(&TextureViewDescriptor::default());
            presenter.copy(&gpu.device, &gpu.queue, &image.view, &target);
        }
    }
}

/// The shortest of two times, if there is one.
///
/// # Arguments
///
/// * `first` - The first one.
/// * `second` - The second one.
fn earliest(first: Option<Duration>, second: Option<Duration>) -> Option<Duration> {
    first.into_iter().chain(second).min()
}

/// A world without any object, which can be drawn as the scene.
///
/// # Arguments
///
/// * `scene` - The scene, for its plugins that draw.
fn empty_world(scene: &World) -> World {
    let mut world = World::new();
    let extensions = scene.resource::<Extensions>();
    world.insert_resource(extensions.map(|it| it.clone()).unwrap_or_default());
    world.insert_resource(Assets::default());
    world
}

/// Versions of the plugins that draw.
///
/// # Arguments
///
/// * `world` - The world that has them.
fn plugins_of(world: &World) -> Option<[u64; 2]> {
    let extensions = world.resource::<Extensions>()?;
    Some([
        extensions.revision::<RenderNodes>(),
        extensions.revision::<Extractors>(),
    ])
}

/// What changes with the files. See [`Assets::files_revision`].
///
/// # Arguments
///
/// * `world` - The scene.
fn files_of(world: &World) -> Option<u64> {
    let assets = world.resource::<Assets>();
    assets.map(|assets| assets.files_revision())
}

/// Errors as a text, one on each line.
///
/// # Arguments
///
/// * `errors` - The errors.
fn join(errors: &[GraphError]) -> String {
    let errors: Vec<_> = errors.iter().map(ToString::to_string).collect();
    errors.join("\n")
}

/// A single pipeline that draws the others over the first one.
///
/// # Arguments
///
/// * `pipelines` - The pipelines. There is at least one.
fn stack(pipelines: &[Arc<Pipeline>]) -> Result<Pipeline, Vec<GraphError>> {
    let mut all = Pipeline::clone(&pipelines[0]);
    for (index, overlay) in pipelines.iter().enumerate().skip(1) {
        let result = all.add_overlay(&format!("overlay {index}"), overlay);
        result.map_err(|error| {
            let problem = Problem::Failed(error.to_string());
            vec![GraphError {
                node: None,
                problem,
            }]
        })?;
    }
    Ok(all)
}

/// A texture that egui can show.
///
/// # Arguments
///
/// * `device` - The graphics card.
/// * `size` - The width and the height, in pixels.
fn create_target(device: &Device, size: Extent3d) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some("view"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: FORMAT,
        usage: TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

/// Gives a texture to egui. The id stays the same if there is one, so that a panel that
/// was already drawn shows the new texture.
///
/// # Arguments
///
/// * `gpu` - The graphics card.
/// * `texture` - The texture.
/// * `id` - The id of the texture that it replaces.
fn register(gpu: &RenderState, texture: &Texture, id: Option<TextureId>) -> TextureId {
    let view = texture.create_view(&TextureViewDescriptor::default());
    let mut renderer = gpu.renderer.write();
    match id {
        Some(id) => {
            let filter = FilterMode::Linear;
            renderer.update_egui_texture_from_wgpu_texture(&gpu.device, &view, filter, id);
            id
        }
        None => renderer.register_native_texture(&gpu.device, &view, FilterMode::Linear),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_wgpu::{RendererOptions, WgpuSetupExisting};
    use engine_api::ecs::{Definition, Resource};
    use render::Gpu;
    use render_api::{
        CreateContext, ExtractContext, Extractor, Format, NodeDesc, NodeKind, Output, OutputPort,
        PassContext, PrepareContext, RenderError, RenderNode, Size, TextureDesc, TextureWrite,
    };
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use std::thread;

    /// What the world must have to be drawn.
    #[derive(Resource)]
    #[resource(id = "test.sun")]
    struct Sun;

    /// What the node needs of it.
    #[derive(Resource)]
    #[resource(id = "test.brightness")]
    struct Brightness;

    struct ExtractBrightness;

    impl Extractor for ExtractBrightness {
        fn provides(&self) -> Definition {
            Definition::resource::<Brightness>()
        }

        fn extract(&self, context: &mut ExtractContext) -> Result<(), RenderError> {
            let sun = context.world.resource::<Sun>();
            sun.ok_or_else(|| RenderError::new("there is no sun"))?;
            context.inputs.insert(Brightness);
            Ok(())
        }
    }

    struct Fill;

    impl NodeKind for Fill {
        fn id(&self) -> &str {
            "fill"
        }

        fn create(&self, _: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
            Ok(Box::new(Fill))
        }
    }

    impl RenderNode for Fill {
        fn describe(&self) -> NodeDesc {
            let color = TextureDesc {
                format: Format::Exact(FORMAT),
                size: Size::Viewport { scale: 1.0 },
                write: TextureWrite::Attachment,
            };
            NodeDesc {
                outputs: vec![OutputPort {
                    name: "color".into(),
                    content: Output::Texture(color),
                }],
                scene: vec![Definition::resource::<Brightness>()],
                ..NodeDesc::default()
            }
        }

        fn prepare(&mut self, _: &PrepareContext) -> Result<(), RenderError> {
            Ok(())
        }

        fn record(&self, _: &mut PassContext) {}
    }

    /// A kind whose nodes can never be created. It counts the tries.
    struct Broken(Arc<AtomicU32>);

    impl NodeKind for Broken {
        fn id(&self) -> &str {
            "broken"
        }

        fn create(&self, _: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
            self.0.fetch_add(1, Relaxed);
            Err(RenderError::new("its shader is wrong"))
        }
    }

    /// The graphics card as egui wants it.
    fn render_state() -> RenderState {
        let Gpu {
            instance,
            adapter,
            device,
            queue,
        } = render_testing::any().clone();
        let setup = WgpuSetupExisting {
            instance,
            adapter,
            device,
            queue,
        };
        egui_kittest::wgpu::create_render_state(setup.into(), RendererOptions::default())
    }

    #[test]
    fn a_pipeline_refused_for_the_scene_is_loaded_once_it_is_fixed() {
        let mut extensions = Extensions::default();
        extensions.provide::<RenderNodes>("fill", Box::new(Fill));
        extensions.provide::<Extractors>("sun", Box::new(ExtractBrightness));
        let mut world = World::default();
        world.insert_resource(extensions);
        let pipeline =
            r#"{ "version": 1, "nodes": { "a": { "kind": "fill" } }, "output": "a.color" }"#;
        let pipeline = Arc::new(Pipeline::from_text(pipeline).unwrap());
        let shaders = ShaderFolder::new("nothing");
        let mut drawn = DrawnView::of(&render_state());
        let mut load = |world: &World| {
            drawn.load(vec![pipeline.clone()], world, None, &shaders, [2; 2]);
            join(&drawn.refused)
        };
        let error = load(&world);
        assert!(error.contains("there is no sun"), "{error}");
        world.insert_resource(Sun);
        thread::sleep(RETRY_PERIOD);
        assert_eq!(load(&world), "");
    }

    #[test]
    fn a_pipeline_that_no_scene_can_fix_is_not_tried_again() {
        let tries = Arc::new(AtomicU32::new(0));
        let mut extensions = Extensions::default();
        extensions.provide::<RenderNodes>("broken", Box::new(Broken(tries.clone())));
        let mut world = World::default();
        world.insert_resource(extensions);
        let pipeline =
            r#"{ "version": 1, "nodes": { "a": { "kind": "broken" } }, "output": "a.color" }"#;
        let pipeline = Arc::new(Pipeline::from_text(pipeline).unwrap());
        let shaders = ShaderFolder::new("nothing");
        let mut drawn = DrawnView::of(&render_state());
        for _ in 0..2 {
            drawn.load(vec![pipeline.clone()], &world, None, &shaders, [2; 2]);
            let error = join(&drawn.refused);
            assert!(error.contains("its shader is wrong"), "{error}");
            thread::sleep(RETRY_PERIOD);
        }
        assert_eq!(tries.load(Relaxed), 1);
    }
}
