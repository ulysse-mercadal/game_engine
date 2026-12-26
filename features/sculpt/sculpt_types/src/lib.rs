//! The mesh that the user sculpts, with what finds and changes a part of it fast, however large it is.

mod change;
mod dab;
mod drawn;
mod footprint;
mod marks;
mod mask;
mod pen;
mod pieces;
mod places;
mod plane;
mod stroke;
mod surface;
mod symmetry;
mod texture;

pub use change::SculptChange;
pub use dab::{Dab, DabPlace, MaskSample, SculptSample, VertexShape};
pub use drawn::DrawnSurface;
pub use footprint::Footprint;
pub use mask::{DrawnMask, MaskInput, ShownMask, is_same_sculpture, mask_of};
pub use pen::PenUse;
pub use plane::{Facing, SculptPlane};
pub use stroke::{MaskEffect, Reach, SculptBrush, SculptEffect, SculptStroke, smooth};
pub use surface::{SculptHit, SculptSurface};
pub use symmetry::SculptSymmetry;
pub use texture::{Laying, Pattern, SculptCamera, SculptTexture, TextureLook, top_for};
