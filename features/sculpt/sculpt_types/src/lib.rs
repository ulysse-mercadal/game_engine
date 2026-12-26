//! The mesh that the user sculpts, with what finds and changes a part of it fast, however large it is.

mod area;
mod change;
mod dab;
mod drawn;
mod drawn_values;
mod footprint;
mod groups;
mod guard;
mod marks;
mod mask;
mod nearby;
mod pen;
mod pieces;
mod places;
mod plane;
mod sculpture;
mod stroke;
mod surface;
mod symmetry;
mod texture;

pub use area::{Area, AreaInput, Outline};
pub use change::SculptChange;
pub use dab::{Dab, DabPlace, MaskSample, SculptSample, VertexShape};
pub use drawn::{DrawnSource, DrawnSurface};
pub use drawn_values::DrawnValues;
pub use footprint::Footprint;
pub use groups::{ShownGroups, group_color, groups_of, new_group};
pub use guard::{Free, Guard, GuardEffect, GuardInput, depth};
pub use mask::{ShownMask, mask_of};
pub use pen::PenUse;
pub use plane::{Facing, SculptPlane};
pub use sculpture::{SculptEdit, SculptInput, is_same_sculpture, is_same_view};
pub use stroke::{Mark, MaskEffect, Reach, SculptBrush, SculptEffect, SculptStroke, smooth};
pub use surface::{SculptHit, SculptSurface};
pub use symmetry::SculptSymmetry;
pub use texture::{Laying, Pattern, SculptCamera, SculptTexture, TextureLook, top_for};
