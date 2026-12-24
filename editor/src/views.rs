//! Draws the scene for the panels that show it.

use crate::panels::Panels;
use editor_api::egui::TextureId;
use editor_api::{View, ViewRequest};
use egui_wgpu::RenderState;
use engine_api::ecs::World;
use engine_api::{Assets, Extensions};
use render::{GraphError, Presenter, Problem, Renderer, ShaderFolder};
use render_api::wgpu::{
    Device, Extent3d, FilterMode, Texture, TextureDescriptor, TextureDimension, TextureFormat,
    TextureUsages, TextureViewDescriptor,
};
use render_api::{Extractors, Pipeline, RenderNodes};
use std::collections::HashMap;
use std::sync::Arc;

/// egui reads the colors of a texture as they are stored, and expects them to be ready
/// for the screen.
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// One renderer for each panel that shows the scene.
pub struct Views {
    gpu: RenderState,
    /// The one of the project.
    pipeline: Arc<Pipeline>,
    shaders: ShaderFolder,
    presenter: Presenter,
    drawn: HashMap<&'static str, DrawnView>,
}

struct DrawnView {
    renderer: Renderer,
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
    pub fn new(gpu: RenderState, pipeline: Pipeline, shaders: ShaderFolder) -> Self {
        Self {
            presenter: Presenter::new(&gpu.device, FORMAT),
            gpu,
            pipeline: Arc::new(pipeline),
            shaders,
            drawn: HashMap::new(),
        }
    }

    /// Draws what the panels asked for. Must be called before egui draws the window.
    /// Returns the errors that were not there the last time.
    pub fn draw(&mut self, world: &World, panels: &mut Panels) -> Vec<String> {
        self.forget_missing(panels);
        let mut new = Vec::new();
        for panel in panels.iter_mut() {
            if let Some(request) = panel.view.take_request() {
                let old = panel.view.errors().to_vec();
                self.draw_one(panel.id, request, world, &mut panel.view);
                let errors = panel.view.errors().iter();
                new.extend(errors.filter(|error| !old.contains(error)).cloned());
            }
        }
        new
    }

    fn draw_one(&mut self, id: &'static str, request: ViewRequest, world: &World, view: &mut View) {
        if request.size.contains(&0) {
            return;
        }
        let drawn = self.drawn.entry(id).or_insert_with(|| {
            let RenderState {
                adapter,
                device,
                queue,
                ..
            } = &self.gpu;
            DrawnView::new(Renderer::new(adapter, device.clone(), queue.clone()))
        });
        if view.take_restart() {
            drawn.loaded = None;
        }
        let size = request.size;
        drawn.renderer.viewpoint = request.viewpoint;
        drawn.renderer.settings = request.settings;
        let pipeline = request.pipeline.unwrap_or_else(|| self.pipeline.clone());
        let pipelines = std::iter::once(pipeline).chain(request.overlays);
        drawn.load(pipelines.collect(), world, &self.shaders, size);
        let result = drawn.renderer.render(world, size);
        let errors = drawn.refused.iter().cloned();
        let errors = errors.chain(result.err().unwrap_or_default());
        let errors = errors.map(|error| error.to_string()).collect();
        drawn.show(&self.gpu, &self.presenter);
        view.finish(drawn.shown.as_ref().map(|shown| shown.id), errors);
    }

    fn forget_missing(&mut self, panels: &Panels) {
        let is_gone = |id: &&str| !panels.iter().any(|panel| panel.id == *id);
        let gone = self.drawn.extract_if(|id, _| is_gone(id));
        for shown in gone.filter_map(|(_, view)| view.shown) {
            self.gpu.renderer.write().free_texture(&shown.id);
        }
    }
}

impl DrawnView {
    fn new(renderer: Renderer) -> Self {
        Self {
            renderer,
            loaded: None,
            refused: Vec::new(),
            shown: None,
        }
    }

    /// Loads the pipelines when they change, and each time a plugin that draws is
    /// reloaded or files change. If they were refused, another size may be fine.
    fn load(
        &mut self,
        pipelines: Vec<Arc<Pipeline>>,
        world: &World,
        shaders: &ShaderFolder,
        size: [u32; 2],
    ) {
        let plugins = world.resource::<Extensions>().map(|extensions| {
            [
                extensions.revision::<RenderNodes>(),
                extensions.revision::<Extractors>(),
            ]
        });
        let assets = world.resource::<Assets>();
        let files = assets.map(|assets| assets.files_revision());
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

/// A single pipeline that draws the others over the first one.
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

/// Keeps the same id if there is one, so that a panel that was already drawn shows the
/// new texture.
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
