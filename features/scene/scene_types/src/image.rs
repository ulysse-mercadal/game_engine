use std::collections::VecDeque;
use std::sync::Arc;

/// Pixels to put on a surface. Whether they are colors or plain numbers depends on
/// what the material does with them.
#[derive(Clone, Debug)]
pub struct Image {
    size: [u32; 2],
    /// Shared by the images that only differ by how they are repeated.
    pixels: Arc<[u8]>,
    /// What is outside of the image, along each side.
    pub wrap: [Wrap; 2],
    pub filter: Filter,
    /// How many times [`replace`](Self::replace) changed it.
    edits: u64,
    /// What the last ones changed.
    changes: VecDeque<Area>,
}

/// A part of an image, in pixels from its top left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub min: [u32; 2],
    pub size: [u32; 2],
}

/// Those who follow an image are rarely late by more edits than this.
const REMEMBERED_CHANGES: usize = 1024;

engine_api::asset!(Image, "scene.image");

/// How an image came to its pixels does not matter.
impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        let look = |image: &Self| (image.size, image.wrap, image.filter);
        look(self) == look(other) && self.pixels == other.pixels
    }
}

impl Eq for Image {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wrap {
    #[default]
    Repeat,
    Mirror,
    /// The pixels of the border go on forever.
    Clamp,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Smooth,
    /// Keeps pixels visible when they are larger than those of the screen.
    Pixelated,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("an image of {width}x{height} cannot have {bytes} bytes")]
pub struct ImageError {
    width: u32,
    height: u32,
    bytes: usize,
}

impl Image {
    /// An image from its pixels.
    ///
    /// # Arguments
    ///
    /// * `size` - Width and height.
    /// * `pixels` - Red, green, blue and alpha, row by row from the top.
    ///
    /// # Errors
    ///
    /// Fails if the image is empty, or if there are not four bytes for each pixel.
    pub fn new(size: [u32; 2], pixels: impl Into<Arc<[u8]>>) -> Result<Self, ImageError> {
        let pixels = pixels.into();
        let [width, height] = size;
        let expected = (u64::from(width) * u64::from(height)).checked_mul(4);
        if pixels.is_empty() || expected != Some(pixels.len() as u64) {
            let bytes = pixels.len();
            return Err(ImageError {
                width,
                height,
                bytes,
            });
        }
        Ok(Self {
            size,
            pixels,
            wrap: [Wrap::default(); 2],
            filter: Filter::default(),
            edits: 0,
            changes: VecDeque::new(),
        })
    }

    /// An image of a single color.
    ///
    /// # Arguments
    ///
    /// * `size` - Width and height.
    /// * `color` - Red, green, blue and alpha.
    ///
    /// # Errors
    ///
    /// Fails if the image is empty.
    ///
    /// # Panics
    ///
    /// Panics if the image needs more than `isize::MAX` bytes.
    pub fn filled(size: [u32; 2], color: [u8; 4]) -> Result<Self, ImageError> {
        let [width, height] = size.map(|side| side as usize);
        Self::new(size, color.repeat(width * height))
    }

    /// Width and height.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Red, green, blue and alpha, row by row from the top.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// The pixels without a copy, for those who need them as they are now.
    pub fn share_pixels(&self) -> Arc<[u8]> {
        self.pixels.clone()
    }

    /// Changes a part of the image. Returns the pixels that were there.
    ///
    /// # Arguments
    ///
    /// * `area` - The part.
    /// * `pixels` - The new pixels, row by row.
    ///
    /// # Errors
    ///
    /// Fails if the part is empty or not in the image, or if there are not four bytes
    /// for each pixel.
    pub fn replace(&mut self, area: Area, pixels: &[u8]) -> Result<Vec<u8>, ImageError> {
        let [width, height] = area.size;
        if !area.is_in(self.size) || pixels.len() != area.pixel_count() * 4 {
            let bytes = pixels.len();
            return Err(ImageError {
                width,
                height,
                bytes,
            });
        }
        let old = self.copy(area);
        let all = Arc::make_mut(&mut self.pixels);
        let row = width as usize * 4;
        for (new, place) in pixels.chunks_exact(row).zip(area.rows(self.size)) {
            all[place].copy_from_slice(new);
        }
        self.edits += 1;
        if self.changes.len() == REMEMBERED_CHANGES {
            self.changes.pop_front();
        }
        self.changes.push_back(area);
        Ok(old)
    }

    /// The pixels of a part of the image, row by row.
    ///
    /// # Arguments
    ///
    /// * `area` - The part.
    ///
    /// # Panics
    ///
    /// Panics if the part goes below the image. One that only goes past the right side
    /// must not be asked for either: it can give pixels of the next row instead.
    pub fn copy(&self, area: Area) -> Vec<u8> {
        let rows = area.rows(self.size);
        rows.flat_map(|row| &self.pixels[row]).copied().collect()
    }

    /// How many times it was changed, for [`changes_since`](Self::changes_since).
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// The parts that changed after this many edits, the oldest first. `None` if it is
    /// too old to know, or if the image does not have that many edits.
    ///
    /// # Arguments
    ///
    /// * `edits` - What [`Self::edits`] gave then.
    pub fn changes_since(&self, edits: u64) -> Option<impl Iterator<Item = Area> + '_> {
        let missed = usize::try_from(self.edits.checked_sub(edits)?).ok()?;
        let known = self.changes.len().checked_sub(missed)?;
        Some(self.changes.iter().skip(known).copied())
    }
}

impl Area {
    /// How many pixels it has.
    pub fn pixel_count(self) -> usize {
        self.size[0] as usize * self.size[1] as usize
    }

    /// Whether it is in an image of this size, and not empty.
    ///
    /// # Arguments
    ///
    /// * `size` - Width and height.
    fn is_in(self, size: [u32; 2]) -> bool {
        let fits = |axis: usize| {
            let end = self.min[axis].checked_add(self.size[axis]);
            self.size[axis] > 0 && end.is_some_and(|end| end <= size[axis])
        };
        fits(0) && fits(1)
    }

    /// Where its rows are in the bytes of an image of this size.
    ///
    /// # Arguments
    ///
    /// * `size` - Width and height.
    pub fn rows(self, size: [u32; 2]) -> impl Iterator<Item = std::ops::Range<usize>> {
        let [left, top] = self.min.map(|it| it as usize);
        let [width, height] = self.size.map(|it| it as usize);
        let stride = size[0] as usize;
        (top..top + height).map(move |y| {
            let start = (y * stride + left) * 4;
            start..start + width * 4
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORNER: Area = Area {
        min: [2, 1],
        size: [2, 2],
    };

    #[test]
    fn a_part_can_be_replaced_and_put_back() {
        let mut image = Image::filled([4, 3], [0; 4]).unwrap();
        let start = image.pixels().to_vec();
        let old = image.replace(CORNER, &[9; 16]).unwrap();
        let changed = image.pixels().chunks(4).map(|pixel| pixel[0]);
        assert_eq!(
            changed.collect::<Vec<_>>(),
            [0, 0, 0, 0, 0, 0, 9, 9, 0, 0, 9, 9]
        );
        assert_eq!(image.copy(CORNER), [9; 16]);
        assert_eq!(image.replace(CORNER, &old).unwrap(), [9; 16]);
        assert_eq!(image.pixels(), start);
    }

    #[test]
    fn a_size_that_overflows_is_refused() {
        assert!(Image::new([1 << 31, 1 << 31], vec![]).is_err());
        assert!(Image::new([1 << 31, (1 << 31) + 1], vec![]).is_err());
    }

    #[test]
    fn a_part_must_be_in_the_image() {
        let mut image = Image::filled([4, 3], [0; 4]).unwrap();
        for min in [[3, 0], [0, 2], [u32::MAX, 0]] {
            let area = Area { min, ..CORNER };
            assert!(image.replace(area, &[9; 16]).is_err());
        }
        assert!(image.replace(CORNER, &[9; 12]).is_err());
        assert_eq!(image.edits(), 0);
    }

    #[test]
    fn it_tells_what_changed_unless_it_is_too_old() {
        let mut image = Image::filled([4, 3], [0; 4]).unwrap();
        let count = |image: &Image, edits| Some(image.changes_since(edits)?.count());
        assert_eq!(count(&image, 0), Some(0));
        for _ in 0..=REMEMBERED_CHANGES {
            image.replace(CORNER, &[9; 16]).unwrap();
        }
        assert_eq!(count(&image, image.edits() - 1), Some(1));
        assert_eq!(count(&image, 1), Some(REMEMBERED_CHANGES));
        assert_eq!(count(&image, 0), None);
        assert_eq!(count(&image, image.edits() + 1), None);
    }
}
