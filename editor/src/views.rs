//! Draws the scene for the panels that show it.

use crate::panels::Panels;
use crate::party::RunningParty;
use editor_api::egui::TextureId;
use editor_api::{View, ViewRequest, ViewStats};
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

/// One renderer for each panel that shows the scene.
pub struct Views {
    gpu: RenderState,
    /// The one of the project.
    pipeline: Arc<Pipeline>,
    shaders: ShaderFolder,
    presenter: Presenter,
    drawn: HashMap<&'static str, DrawnView>,
    /// Draws what is not in the scene, such as the pictures of models.
    apart: Option<DrawnView>,
    is_waiting: bool,
    stats: Vec<ViewStats>,
    memory: MemoryCheck,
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
            apart: None,
            is_waiting: false,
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
        }
        new
    }

    /// Whether the last call to [`draw`](Self::draw) left out a part of the scene, which comes
    /// with the next ones.
    pub fn is_waiting(&self) -> bool {
        self.is_waiting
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
        let size = request.size;
        drawn.renderer.viewpoint = request.viewpoint;
        drawn.renderer.settings = request.settings;
        let pipeline = request.pipeline.unwrap_or_else(|| self.pipeline.clone());
        let pipelines = std::iter::once(pipeline).chain(request.overlays);
        let files = files_of(world);
        drawn.load(pipelines.collect(), world, files, &self.shaders, size);
        let result = drawn.renderer.render(world, size);
        self.is_waiting |= drawn.renderer.is_waiting();
        let errors = drawn.refused.iter().cloned();
        let errors = errors.chain(result.err().unwrap_or_default());
        let errors = errors.map(|error| error.to_string()).collect();
        drawn.show(&self.gpu, &self.presenter);
        view.finish(drawn.shown.as_ref().map(|shown| shown.id), errors);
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
        let mut apart = World::new();
        let extensions = world.resource::<Extensions>();
        apart.insert_resource(extensions.map(|it| it.clone()).unwrap_or_default());
        apart.insert_resource(Assets::default());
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
        let is_gone = |id: &&str| !panels.iter().any(|panel| panel.id == *id);
        let gone = self.drawn.extract_if(|id, _| is_gone(id));
        for shown in gone.filter_map(|(_, view)| view.shown) {
            self.gpu.renderer.write().free_texture(&shown.id);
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

    /// Loads the pipelines when they change, and each time a plugin that draws is
    /// reloaded or files change. If they were refused, another size may be fine.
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
        let plugins = world.resource::<Extensions>().map(|extensions| {
            [
                extensions.revision::<RenderNodes>(),
                extensions.revision::<Extractors>(),
            ]
        });
        let new = Loaded {
            pipelines,
            plugins,
            files,
            size,
        };
        let is_done = |old: &Loaded| {
            let is_same_size = old.size == size || self.refused.is_empty();
            let is_same_code = (old.plugins, old.files) == (new.plugins, new.files);
            is_same_size && is_same_code && old.pipelines == new.pipelines
        };
        if self.loaded.as_ref().is_some_and(is_done) {
            return;
        }
        let result = stack(&new.pipelines)
            .and_then(|pipeline| self.renderer.load(pipeline, world, shaders, size));
        self.refused = result.err().unwrap_or_default();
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
