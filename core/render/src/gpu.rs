use render_api::wgpu::{
    self, Adapter, AdapterInfo, Backends, Buffer, BufferDescriptor, BufferUsages,
    COPY_BYTES_PER_ROW_ALIGNMENT, CommandEncoderDescriptor, Device, DeviceDescriptor, Features,
    Instance, InstanceDescriptor, MapMode, PollType, PowerPreference, Queue, RequestAdapterOptions,
    Surface, TexelCopyBufferInfo, TexelCopyBufferLayout, Texture,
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
    pub fn headless(backends: Backends) -> Result<Self, GpuError> {
        let instance = Instance::new(InstanceDescriptor {
            backends,
            ..InstanceDescriptor::new_without_display_handle()
        });
        Self::open(instance, None)
    }

    /// Opens the fastest card that can draw in a window.
    pub fn for_surface(instance: Instance, surface: &Surface) -> Result<Self, GpuError> {
        Self::open(instance, Some(surface))
    }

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
    pub fn read(&self, texture: &Texture) -> Result<Vec<u8>, GpuError> {
        let Some(pixel) = texture.format().block_copy_size(None) else {
            let message = format!("{:?} has no single size", texture.format());
            return Err(GpuError::Read(message));
        };
        let row = texture.width() * pixel;
        let padded_row = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.copy_to_buffer(texture, padded_row);
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(MapMode::Read, .., move |result| {
            // Nobody listens anymore if waiting for the card failed.
            let _ = sender.send(result);
        });
        let failed = |error: &dyn std::fmt::Display| GpuError::Read(error.to_string());
        let waited = self.device.poll(PollType::wait_indefinitely());
        waited.map_err(|error| failed(&error))?;
        let mapped = receiver.recv().map_err(|error| failed(&error))?;
        mapped.map_err(|error| failed(&error))?;
        let bytes = buffer.get_mapped_range(..);
        let bytes = bytes.map_err(|error| failed(&error))?;
        let rows = bytes.chunks_exact(padded_row as usize);
        Ok(rows
            .flat_map(|padded| &padded[..row as usize])
            .copied()
            .collect())
    }

    fn copy_to_buffer(&self, texture: &Texture, bytes_per_row: u32) -> Buffer {
        let buffer = self.device.create_buffer(&BufferDescriptor {
            label: Some("read back"),
            size: u64::from(bytes_per_row) * u64::from(texture.height()),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let descriptor = CommandEncoderDescriptor::default();
        let mut encoder = self.device.create_command_encoder(&descriptor);
        let destination = TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: None,
            },
        };
        encoder.copy_texture_to_buffer(texture.as_image_copy(), destination, texture.size());
        self.queue.submit([encoder.finish()]);
        buffer
    }

    pub fn info(&self) -> AdapterInfo {
        self.adapter.get_info()
    }
}

/// Everything the card can do, so that nodes can use it. Mapping any buffer is left
/// out because it slows down cards that have their own memory.
fn stable_features(adapter: &Adapter) -> Features {
    let unwanted = Features::all_experimental_mask() | Features::MAPPABLE_PRIMARY_BUFFERS;
    adapter.features() - unwanted
}
