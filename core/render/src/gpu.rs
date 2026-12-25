use crate::Readback;
use render_api::wgpu::{
    self, Adapter, AdapterInfo, Backends, Device, DeviceDescriptor, Features, Instance,
    InstanceDescriptor, PowerPreference, Queue, RequestAdapterOptions, Surface, Texture,
};

/// The graphics card, opened with one of the graphics APIs of the system.
#[derive(Clone, Debug)]
pub struct Gpu {
    pub instance: Instance,
    pub adapter: Adapter,
    pub device: Device,
    pub queue: Queue,
}

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("no graphics card can be used: {0}")]
    NotFound(wgpu::RequestAdapterError),
    #[error("the graphics card cannot be opened: {0}")]
    Open(#[from] wgpu::RequestDeviceError),
    #[error("the pixels cannot be read: {0}")]
    Read(String),
}

impl Gpu {
    /// Opens the fastest card that supports one of `backends`, without a window.
    ///
    /// # Arguments
    ///
    /// * `backends` - The graphics APIs to try.
    ///
    /// # Errors
    ///
    /// Fails if no card is found, or if it cannot be opened.
    pub fn headless(backends: Backends) -> Result<Self, GpuError> {
        let instance = Instance::new(InstanceDescriptor {
            backends,
            ..InstanceDescriptor::new_without_display_handle()
        });
        Self::open(instance, None)
    }

    /// Opens the fastest card that can draw in a window.
    ///
    /// # Arguments
    ///
    /// * `instance` - What the surface was made from.
    /// * `surface` - The surface of the window.
    ///
    /// # Errors
    ///
    /// Fails if no card can draw in the window, or if it cannot be opened.
    pub fn for_surface(instance: Instance, surface: &Surface) -> Result<Self, GpuError> {
        Self::open(instance, Some(surface))
    }

    /// Opens the fastest card.
    ///
    /// # Arguments
    ///
    /// * `instance` - What looks for the cards.
    /// * `surface` - The window to draw in, if there is one.
    fn open(instance: Instance, surface: Option<&Surface>) -> Result<Self, GpuError> {
        let options = RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: surface,
            ..RequestAdapterOptions::default()
        };
        let adapter =
            pollster::block_on(instance.request_adapter(&options)).map_err(GpuError::NotFound)?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Self::descriptor(&adapter)))?;
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }

    /// How to open a card so that nodes can use all it can do.
    ///
    /// # Arguments
    ///
    /// * `adapter` - The card.
    pub fn descriptor(adapter: &Adapter) -> DeviceDescriptor<'static> {
        DeviceDescriptor {
            label: Some("engine"),
            required_features: stable_features(adapter),
            required_limits: adapter.limits(),
            ..DeviceDescriptor::default()
        }
    }

    /// Copies the pixels of a color texture, row by row from the top. This waits for
    /// the card, so it is meant for exports and tests, not for each frame.
    ///
    /// # Arguments
    ///
    /// * `texture` - The texture.
    ///
    /// # Errors
    ///
    /// Fails if its format has no fixed size for a pixel, or if the card cannot give
    /// the pixels.
    pub fn read(&self, texture: &Texture) -> Result<Vec<u8>, GpuError> {
        Readback::start(&self.device, &self.queue, texture)?.wait(&self.device)
    }

    /// Name, maker and driver of the card.
    pub fn info(&self) -> AdapterInfo {
        self.adapter.get_info()
    }
}

/// Everything the card can do, so that nodes can use it. Mapping any buffer is left
/// out because it slows down cards that have their own memory.
///
/// # Arguments
///
/// * `adapter` - The card.
fn stable_features(adapter: &Adapter) -> Features {
    let unwanted = Features::all_experimental_mask() | Features::MAPPABLE_PRIMARY_BUFFERS;
    adapter.features() - unwanted
}
