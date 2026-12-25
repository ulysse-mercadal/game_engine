//! What plugins of the editor share about materials: the images that a material can have, how
//! to show one flat, and which parts of the objects have a material.

mod image_view;
mod parts;
mod slot;

pub use image_view::{ImagePlace, ImageView, can_show};
pub use parts::{ChosenPart, MaterialPart, assign, drawn, part_names, parts_of, parts_with};
pub use slot::{MaterialSlot, MaterialSlots, SlotPart, add_image, slots};
