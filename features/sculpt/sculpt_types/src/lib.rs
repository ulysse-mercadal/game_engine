//! The mesh that the user sculpts, with what finds and changes a part of it fast, however large it is.

mod drawn;
mod marks;
mod pieces;
mod surface;

pub use drawn::{DrawnPart, DrawnSurface};
pub use surface::{SculptHit, SculptSurface};
