//! Paints images with a brush, on themselves or on the surface of a model. It knows nothing of
//! windows: a [`Canvas`] tells which pixels a brush touches, and a [`Stroke`] changes them.

mod canvas;
mod clip;
mod cover;
mod flat;
mod model;
mod path;
mod pixels;
mod seams;
mod stroke;

pub use canvas::{Blend, Canvas, Dab, Effect, Falloff, Sample, Touched};
pub use cover::{Cover, UvTriangle};
pub use flat::FlatCanvas;
pub use model::{Corner, Look, ModelCanvas, Rules, Triangle};
pub use path::{BrushPath, Mark};
pub use pixels::Pixels;
pub use seams::Seams;
pub use stroke::{Brush, Finished, Stroke};
