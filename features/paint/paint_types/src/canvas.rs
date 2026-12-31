use crate::Pixels;
use glam::{UVec2, Vec2, Vec4};

/// A mark of the brush.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dab {
    /// On the screen, in points.
    pub center: Vec2,
    pub radius: f32,
}

impl Dab {
    /// From 0 at the center to 1 at the border. `None` out of the brush.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    pub fn distance(&self, place: Vec2) -> Option<f32> {
        let distance = place.distance(self.center) / self.radius;
        (distance < 1.0).then_some(distance)
    }
}

/// A pixel of the image that a brush touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touched {
    /// Position in the image, row by row.
    pub index: u32,
    /// Where it is on the screen.
    pub place: Vec2,
    /// See [`Dab::distance`].
    pub distance: f32,
    /// How much of it the user sees, from 0 to 1.
    pub visibility: f32,
}

/// Something on the screen that shows an image.
pub trait Canvas {
    /// Finds the pixels under a brush. The same one may come several times. Returns how many
    /// things it went through to find them, which tells how long it took.
    ///
    /// # Arguments
    ///
    /// * `dab` - Where the brush is, and its size.
    /// * `found` - Gets each pixel.
    fn touch(&self, dab: &Dab, found: &mut dyn FnMut(Touched)) -> u64;

    /// The point of the image at a place of the screen, in pixels from its top left. `None` if
    /// the image is not there.
    ///
    /// # Arguments
    ///
    /// * `place` - On the screen.
    fn at(&self, place: Vec2) -> Option<Vec2>;

    /// The pixels around one of them that go together, such as those with a similar color.
    ///
    /// # Arguments
    ///
    /// * `start` - Where to start from, in pixels from the top left of the image.
    /// * `pixels` - The colors of the image.
    /// * `tolerance` - How far a color can be from the first one, from 0 to 1.
    fn area(&self, start: Vec2, pixels: &Pixels, tolerance: f32) -> Vec<u32>;
}

/// What an [`Effect`] knows about a pixel.
pub struct Sample<'a> {
    pub canvas: &'a dyn Canvas,
    /// As they are before this dab.
    pub pixels: &'a Pixels,
    /// As they were before the stroke.
    pub before: &'a Pixels,
    /// The one to change.
    pub pixel: UVec2,
    pub place: Vec2,
    /// The color that the user chose. Every color here is as on the screen, from 0 to 1, with
    /// the opacity last.
    pub color: Vec4,
    /// How far the brush went since the last dab.
    pub motion: Vec2,
    /// From the brush to the place that the user chose to copy, if any.
    pub source: Option<Vec2>,
}

/// The color that a brush puts on a pixel. `None` to leave it.
pub type Effect = fn(&Sample) -> Option<Vec4>;

/// Mixes the color of the image and the one of the brush. The last number is how much of the
/// brush there is, from 0 to 1.
pub type Blend = fn(Vec4, Vec4, f32) -> Vec4;

/// Strength of the brush from its center, at 0, to its border, at 1.
pub type Falloff = fn(f32) -> f32;
