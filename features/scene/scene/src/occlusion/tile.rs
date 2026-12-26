/// How many pixels there are along a side of a tile.
pub const SIDE: usize = 8;

/// How far the closest surfaces are in a square of pixels. They cover it one after the other, so what covers a part of
/// it waits for the rest.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tile {
    /// Everything is at least as close as that. 0 is nothing.
    whole: f32,
    /// The pixels where something is closer, one bit for each, row by row.
    pixels: u64,
    /// What covers these pixels is at least as close as that.
    part: f32,
}

impl Tile {
    /// Draws something over a part of the tile.
    ///
    /// # Arguments
    ///
    /// * `spans` - Where it starts and stops in each row, in pixels of the image.
    /// * `first` - Where the tile starts.
    /// * `depth` - How close it is, at its furthest pixel.
    pub fn cover(&mut self, spans: &[[usize; 2]; SIDE], first: usize, depth: f32) {
        if depth <= self.whole {
            return;
        }
        let rows = spans.map(|span| {
            let [start, end] = span.map(|end| end.clamp(first, first + SIDE) - first);
            columns(start, end)
        });
        let pixels = u64::from_le_bytes(rows);
        if pixels == u64::MAX {
            self.close(depth);
            return;
        }
        let is_far = depth - self.part > self.part - self.whole;
        if self.pixels == 0 || is_far {
            (self.pixels, self.part) = (pixels, depth);
            return;
        }
        self.pixels |= pixels;
        self.part = self.part.min(depth);
        if self.pixels == u64::MAX {
            self.close(self.part);
        }
    }

    /// Remembers that everything is covered.
    ///
    /// # Arguments
    ///
    /// * `depth` - How close it is.
    fn close(&mut self, depth: f32) {
        self.whole = depth;
        if self.part <= depth {
            self.pixels = 0;
        }
    }

    /// Whether some pixels have something closer than a depth.
    ///
    /// # Arguments
    ///
    /// * `depth` - The depth.
    /// * `pixels` - Gives the pixels, one bit for each. It is only asked when that matters.
    pub fn hides(&self, depth: f32, pixels: impl FnOnce() -> u64) -> bool {
        self.whole > depth || self.part > depth && pixels() & !self.pixels == 0
    }
}

/// The bits of some pixels of a row.
///
/// # Arguments
///
/// * `start` - The first one.
/// * `end` - The one after the last one.
fn columns(start: usize, end: usize) -> u8 {
    let before = |end: usize| (1_u16 << end) - 1;
    (before(end.max(start)) & !before(start)) as u8
}

/// The bits of a rectangle of pixels.
///
/// # Arguments
///
/// * `across` - The first and the last columns.
/// * `rows` - The first and the last rows.
pub fn rectangle(across: [usize; 2], rows: [usize; 2]) -> u64 {
    let row = columns(across[0], across[1] + 1);
    let row = |index| {
        if (rows[0]..=rows[1]).contains(&index) {
            row
        } else {
            0
        }
    };
    u64::from_le_bytes(std::array::from_fn(row))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spans that are the same in each row.
    ///
    /// # Arguments
    ///
    /// * `start` - The first pixel.
    /// * `end` - The one after the last one.
    fn band(start: usize, end: usize) -> [[usize; 2]; SIDE] {
        [[start, end]; SIDE]
    }

    #[test]
    fn two_halves_make_a_whole() {
        let mut tile = Tile::default();
        let [left, all] = [[0, 3], [0, 7]].map(|columns| rectangle(columns, [0, 7]));
        tile.cover(&band(0, 20), 16, 0.5);
        assert!(tile.hides(0.4, || left) && !tile.hides(0.4, || all));
        assert!(!tile.hides(0.5, || left));
        tile.cover(&band(20, 90), 16, 0.6);
        assert!(tile.hides(0.4, || all) && !tile.hides(0.5, || all));
    }

    #[test]
    fn what_is_closer_is_not_lost_behind_what_is_far() {
        let mut tile = Tile::default();
        let all = rectangle([0, 7], [0, 7]);
        tile.cover(&band(0, 5), 0, 0.1);
        tile.cover(&band(0, 5), 0, 0.8);
        tile.cover(&band(5, 8), 0, 0.7);
        assert!(tile.hides(0.6, || all));
        tile.cover(&band(0, 8), 0, 0.3);
        assert!(tile.hides(0.6, || all));
        tile.cover(&band(0, 8), 0, 0.9);
        assert!(tile.hides(0.8, || all));
    }

    #[test]
    fn a_rectangle_has_its_pixels() {
        assert_eq!(rectangle([0, 0], [0, 0]), 1);
        assert_eq!(rectangle([6, 7], [1, 2]), 0xC0_C000);
        assert_eq!(rectangle([0, 7], [0, 7]), u64::MAX);
    }
}
