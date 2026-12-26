//! The mesh that the user sculpts, with what finds and changes a part of it fast, however large it is.

mod area;
mod area_volume;
mod around;
mod change;
mod cloth;
mod cloth_links;
mod cloth_stroke;
mod cloth_work;
mod colors;
mod dab;
mod drawn;
mod drawn_values;
mod filter;
mod fine;
mod fine_drawn;
mod fine_stroke;
mod footprint;
mod grip;
mod groups;
mod guard;
mod marks;
mod mask;
mod nearby;
mod outline_loops;
mod paint;
mod pen;
mod pieces;
mod pivot;
mod places;
mod plane;
mod sculpture;
mod slide;
mod stroke;
mod surface;
mod symmetry;
mod texture;
mod transform;

pub use area::{Area, AreaInput, Outline};
pub use area_volume::{AreaForm, AreaStart, NoVolume};
pub use change::SculptChange;
pub use cloth::{ClothArea, ClothDrive, ClothFeel};
pub use colors::MeshColors;
pub use dab::{Dab, DabPlace, MaskSample, SculptSample, VertexShape};
pub use drawn::{DrawnSource, DrawnSurface};
pub use drawn_values::DrawnValues;
pub use filter::{
    ClothFilter, ColorFilter, ColorFilterInput, FilterEffect, FilterInput, FilterWay, FilterWork,
    SculptFilter, ShapeFilter,
};
pub use fine::FineSurface;
pub use fine_drawn::FineDrawn;
pub use footprint::Footprint;
pub use grip::{GripEffect, GripInput, Gripped, Hinge};
pub use groups::{ShownGroups, group_color, groups_of, new_group};
pub use guard::{Free, Guard, GuardEffect, GuardInput, depth};
pub use mask::{ShownMask, mask_of};
pub use paint::{ColorEffect, ColorSample, Laid, Paint, PaintEffect, PaintInput, Toward};
pub use pen::PenUse;
pub use pivot::PivotInput;
pub use plane::{Facing, SculptPlane};
pub use sculpture::{SculptEdit, SculptInput, is_same_sculpture, is_same_view};
pub use stroke::{Cloth, Mark, MaskEffect, Reach, SculptBrush, SculptEffect, SculptStroke, smooth};
pub use surface::{SculptHit, SculptSurface};
pub use symmetry::SculptSymmetry;
pub use texture::{Laying, Pattern, SculptCamera, SculptTexture, TextureLook, top_for};
pub use transform::SculptTransform;
