use crate::GpuError;
use render_api::wgpu::{
    Buffer, BufferAsyncError, BufferDescriptor, BufferUsages, COPY_BYTES_PER_ROW_ALIGNMENT,
    CommandEncoderDescriptor, Device, MapMode, PollType, Queue, TexelCopyBufferInfo,
    TexelCopyBufferLayout, Texture,
};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Pixels that the card is sending. It takes a few frames, unless the device is polled.
pub struct Readback {
    buffer: Buffer,
    /// In bytes, without what is added at the end of each one.
    row: u32,
    padded_row: u32,
    mapped: Receiver<Result<(), BufferAsyncError>>,
}

impl Readback {
    /// Starts to copy the pixels of a color texture. They are lost, without an error, if
    /// the result is dropped before they are there.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    /// * `queue` - Where to send the commands.
    /// * `texture` - The texture.
    ///
    /// # Errors
    ///
    /// Fails if the format has no fixed size for a pixel.
    pub fn start(device: &Device, queue: &Queue, texture: &Texture) -> Result<Self, GpuError> {
        let Some(pixel) = texture.format().block_copy_size(None) else {
            let message = format!("{:?} has no single size", texture.format());
            return Err(GpuError::Read(message));
        };
        let row = texture.width() * pixel;
        let padded_row = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = copy_to_buffer(device, queue, texture, padded_row);
        let (sender, mapped) = channel();
        buffer.map_async(MapMode::Read, .., move |result| {
            _ = sender.send(result);
        });
        Ok(Self {
            buffer,
            row,
            padded_row,
            mapped,
        })
    }

    /// The pixels, row by row from the top. `None` while they are not there.
    pub fn take(&self) -> Option<Result<Vec<u8>, GpuError>> {
        match self.mapped.try_recv() {
            Ok(mapped) => Some(self.pixels(mapped)),
            Err(TryRecvError::Empty) => None,
            Err(error) => Some(Err(GpuError::Read(error.to_string()))),
        }
    }

    /// Waits for the pixels. If another thread polls the same device, that thread may
    /// be the one that receives the answer of the card, so the pixels can come a bit
    /// after the poll.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    ///
    /// # Errors
    ///
    /// Fails if the card cannot give the pixels.
    pub fn wait(self, device: &Device) -> Result<Vec<u8>, GpuError> {
        let failed = |error: &dyn std::fmt::Display| GpuError::Read(error.to_string());
        let waited = device.poll(PollType::wait_indefinitely());
        waited.map_err(|error| failed(&error))?;
        let mapped = self.mapped.recv().map_err(|error| failed(&error))?;
        self.pixels(mapped)
    }

    /// Copies the pixels, without what the card adds at the end of each row.
    ///
    /// # Arguments
    ///
    /// * `mapped` - Whether the card gives access to them.
    fn pixels(&self, mapped: Result<(), BufferAsyncError>) -> Result<Vec<u8>, GpuError> {
        mapped.map_err(|error| GpuError::Read(error.to_string()))?;
        let bytes = self.buffer.get_mapped_range(..);
        let bytes = bytes.map_err(|error| GpuError::Read(error.to_string()))?;
        let rows = bytes.chunks_exact(self.padded_row as usize);
        let rows = rows.flat_map(|padded| &padded[..self.row as usize]);
        Ok(rows.copied().collect())
    }
}

/// Copies a texture to a buffer that the CPU can read.
///
/// # Arguments
///
/// * `device` - The card.
/// * `queue` - Where to send the commands.
/// * `texture` - The texture.
/// * `bytes_per_row` - Size of a row in the buffer.
fn copy_to_buffer(device: &Device, queue: &Queue, texture: &Texture, bytes_per_row: u32) -> Buffer {
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some("read back"),
        size: u64::from(bytes_per_row) * u64::from(texture.height()),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    let destination = TexelCopyBufferInfo {
        buffer: &buffer,
        layout: TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: None,
        },
    };
    encoder.copy_texture_to_buffer(texture.as_image_copy(), destination, texture.size());
    queue.submit([encoder.finish()]);
    buffer
}
