use ai_link::{Content, Reply};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use editor_api::egui::{ColorImage, Context, vec2};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::imageops::{self, FilterType as Resize};
use image::{ImageError, RgbaImage};
use std::sync::{Arc, OnceLock};

/// A picture of the window that is being made, by another thread since it takes long.
pub struct Picture(Arc<OnceLock<Reply>>);

impl Picture {
    /// Asks the window for a picture, which is ready some frames later.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The window.
    pub fn take(ctx: &Context) -> Self {
        let made = Arc::new(OnceLock::new());
        let (filled, waiting) = (made.clone(), ctx.clone());
        ctx.request_screenshot(move |image| {
            std::thread::spawn(move || {
                _ = filled.set(encode(&image, waiting.pixels_per_point()));
                waiting.request_repaint();
            });
        });
        Self(made)
    }

    /// The answer for the AI, once it is ready.
    pub fn reply(&self) -> Option<Reply> {
        self.0.get().cloned()
    }
}

/// One point of the window is one pixel, for the places in the picture to be those to click.
///
/// # Arguments
///
/// * `image` - The picture of the window.
/// * `pixels_per_point` - How many pixels a point of the window has.
fn encode(image: &ColorImage, pixels_per_point: f32) -> Reply {
    let pixels = image.as_raw().to_vec();
    let [width, height] = image.resolution().map(|size| size as u32);
    let Some(mut picture) = RgbaImage::from_raw(width, height, pixels) else {
        return Reply::error("the picture is not whole");
    };
    let size = vec2(width as f32, height as f32) / pixels_per_point;
    let size = [size.x, size.y].map(|size| (size.round() as u32).max(1));
    if size != [width, height] {
        picture = imageops::resize(&picture, size[0], size[1], Resize::Triangle);
    }
    match to_png(&picture) {
        Ok(png) => Reply {
            content: vec![Content::Image {
                data: STANDARD.encode(png),
                mime_type: "image/png".to_owned(),
            }],
            is_error: false,
        },
        Err(error) => Reply::error(error.to_string()),
    }
}

/// A picture as a PNG file, which is made fast rather than small.
///
/// # Arguments
///
/// * `picture` - The picture.
fn to_png(picture: &RgbaImage) -> Result<Vec<u8>, ImageError> {
    let mut png = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive);
    picture.write_with_encoder(encoder)?;
    Ok(png)
}
