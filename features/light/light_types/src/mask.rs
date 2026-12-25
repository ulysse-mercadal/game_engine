/// What the light of a [`PointLight`](crate::PointLight) goes through, such as the pattern of
/// a lantern. Its name is the path of an image.
///
/// The image is unrolled around the light, as a map of the Earth is: its middle is in front of
/// the light, its top above. Its colors are those that go through.
pub struct LightMask {
    /// Each one is half as large as the one before.
    levels: Vec<Vec<u8>>,
}

engine_api::asset!(LightMask, "light.mask");

impl LightMask {
    /// Every mask has the same size, so that a pass can read all of them at once.
    pub const SIZE: [u32; 2] = [1024, 512];
    pub const LEVELS: u32 = 10;

    /// A mask from its pixels. `None` unless there are as many levels as needed, with
    /// the right sizes.
    ///
    /// # Arguments
    ///
    /// * `levels` - Red, green, blue and alpha, row by row from the top, from the largest level to the smallest. The colors are those of a screen, and alpha is not used.
    pub fn new(levels: Vec<Vec<u8>>) -> Option<Self> {
        let sizes = levels.iter().map(Vec::len);
        let expected = (0..Self::LEVELS).map(|level| {
            let [width, height] = Self::level_size(level);
            (width * height * 4) as usize
        });
        sizes.eq(expected).then_some(Self { levels })
    }

    /// Width and height of a level.
    ///
    /// # Arguments
    ///
    /// * `level` - The level, from 0 for the largest, less than [`LEVELS`](Self::LEVELS).
    pub fn level_size(level: u32) -> [u32; 2] {
        Self::SIZE.map(|side| side >> level)
    }

    /// From the largest one.
    pub fn levels(&self) -> impl Iterator<Item = &[u8]> {
        self.levels.iter().map(Vec::as_slice)
    }
}
