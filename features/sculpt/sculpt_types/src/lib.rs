//! The mesh that the user sculpts, with what finds and changes a part of it fast, however large it is.

mod dab;
mod drawn;
mod marks;
mod pieces;
mod stroke;
mod surface;

pub use dab::{Dab, DabPlace, SculptSample};
pub use drawn::DrawnSurface;
pub use stroke::{Reach, SculptBrush, SculptEffect, SculptStroke};
pub use surface::{SculptHit, SculptSurface};
