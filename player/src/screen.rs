use engine_api::ecs::World;
use project::Project;
use render::{Gpu, GraphError, Presenter, Renderer, SMOOTH_SENDING};
use render_api::wgpu::{
    Backends, CurrentSurfaceTexture, Instance, InstanceDescriptor, PresentMode, Surface,
    SurfaceConfiguration, TextureFormat, TextureViewDescriptor,
};
use std::error::Error;
use std::sync::Arc;
use winit::dpi::PhysicalSize;
use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window;

/// Formats that a [`Presenter`] can write in, best first. The ones in `Srgb` are written
/// through a view that does not convert the colors.
const FORMATS: [TextureFormat; 4] = [
    TextureFormat::Bgra8Unorm,
    TextureFormat::Rgba8Unorm,
    TextureFormat::Bgra8UnormSrgb,
    TextureFormat::Rgba8UnormSrgb,
];

/// Draws the game in a window.
pub struct Screen {
    gpu: Gpu,
    surface: Surface<'static>,
    configuration: SurfaceConfiguration,
    renderer: Renderer,
    presenter: Presenter,
}

impl Screen {
    /// Gets ready to draw in a window. Nothing is loaded yet.
    ///
    /// # Arguments
    ///
    /// * `window` - The window.
    /// * `display` - What the window is shown by.
    /// * `backends` - The graphics APIs that can be used.
    ///
    /// # Errors
    ///
    /// Fails if no graphics card can draw in the window.
    pub fn new(
        window: Arc<Window>,
        display: OwnedDisplayHandle,
        backends: Backends,
    ) -> Result<Self, Box<dyn Error>> {
        let size = window.inner_size();
        let instance = Instance::new(InstanceDescriptor {
            backends,
            ..InstanceDescriptor::new_with_display_handle(Box::new(display))
        });
        let surface = instance.create_surface(window)?;
        let gpu = Gpu::for_surface(instance, &surface)?;
        let known = surface.get_capabilities(&gpu.adapter).formats;
        let format = FORMATS.into_iter().find(|format| known.contains(format));
        let format = format.ok_or("the window has no format that the engine can write")?;
        let written = format.remove_srgb_suffix();
        let configuration =
            surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1));
        let configuration = SurfaceConfiguration {
            format,
            view_formats: vec![written],
            present_mode: PresentMode::AutoVsync,
            ..configuration.ok_or("the graphics card cannot draw in the window")?
        };
        surface.configure(&gpu.device, &configuration);
        Ok(Self {
            renderer: Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone()),
            presenter: Presenter::new(&gpu.device, written),
            gpu,
            surface,
            configuration,
        })
    }

    /// Gets ready to draw with the pipeline of the project.
    ///
    /// # Arguments
    ///
    /// * `project` - The project.
    /// * `world` - The world of the game.
    ///
    /// # Errors
    ///
    /// Fails if the project has no valid pipeline, or if it cannot be loaded.
    pub fn load(&mut self, project: &Project, world: &World) -> Result<(), Box<dyn Error>> {
        let pipeline = project.pipeline()?;
        let loaded = self
            .renderer
            .load(pipeline, world, &project.shaders(), self.size());
        loaded.map_err(|errors| texts(&errors).join("\n").into())
    }

    /// Follows the size of the window. A window that is hidden has no size, and keeps
    /// the last one.
    ///
    /// # Arguments
    ///
    /// * `size` - The new size, in pixels.
    pub fn resize(&mut self, size: PhysicalSize<u32>) {
        if size.width > 0 && size.height > 0 {
            self.configuration.width = size.width;
            self.configuration.height = size.height;
            self.configure();
        }
    }

    /// Draws a frame. Returns why the image could not be drawn, in which case the
    /// window shows the one before, or an empty list if all went well. `None` if the
    /// window cannot show anything now, for example because nobody can see it. The
    /// first image waits for everything, then the game must not stop: what is new is
    /// sent little by little.
    ///
    /// # Arguments
    ///
    /// * `world` - The world of the game.
    /// * `window` - The window.
    pub fn draw(&mut self, world: &World, window: &Window) -> Option<Vec<String>> {
        let target = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture)
            | CurrentSurfaceTexture::Suboptimal(texture) => texture,
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                self.configure();
                return None;
            }
            _ => return None,
        };
        let result = self.renderer.render(world, self.size());
        if let Some(image) = self.renderer.image()
            && image.texture.size() == target.texture.size()
        {
            let view = target.texture.create_view(&TextureViewDescriptor {
                format: self.configuration.view_formats.first().copied(),
                ..TextureViewDescriptor::default()
            });
            let Gpu { device, queue, .. } = &self.gpu;
            self.presenter.copy(device, queue, &image.view, &view);
        }
        if result.is_ok() {
            self.renderer.sending_limit = Some(SMOOTH_SENDING);
        }
        window.pre_present_notify();
        self.gpu.queue.present(target);
        Some(result.err().map_or_else(Vec::new, |errors| texts(&errors)))
    }

    fn size(&self) -> [u32; 2] {
        [self.configuration.width, self.configuration.height]
    }

    fn configure(&self) {
        self.surface
            .configure(&self.gpu.device, &self.configuration);
    }
}

/// What went wrong, for the user.
///
/// # Arguments
///
/// * `errors` - The errors.
fn texts(errors: &[GraphError]) -> Vec<String> {
    errors.iter().map(ToString::to_string).collect()
}
