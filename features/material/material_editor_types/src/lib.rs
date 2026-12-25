//! What plugins of the editor share about materials: the images that a material can have, and
//! how to show one flat.

mod image_view;
mod slot;

pub use image_view::{ImagePlace, ImageView, can_show};
pub use slot::{MaterialSlot, MaterialSlots, SlotPart, add_image, slots};
