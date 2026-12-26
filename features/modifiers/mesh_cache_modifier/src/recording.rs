use glam::Vec3;
use modeling_types::ModifierError;

/// How a PC2 file starts.
const PC2: &[u8] = b"POINTCACHE2\0";
/// Bytes of a number.
const NUMBER: usize = 4;
/// Bytes of a place.
const PLACE: usize = 3 * NUMBER;

/// The places of the vertices of a mesh, image by image.
pub struct Recording<'a> {
    /// All the places of an image, then those of the next one.
    places: &'a [u8],
    vertices: usize,
    images: usize,
    is_big_endian: bool,
}

impl<'a> Recording<'a> {
    /// Looks at what is in a file. Those that are not PC2 are MDD: nothing in them says what they are.
    ///
    /// # Arguments
    ///
    /// * `file` - What is in the file.
    ///
    /// # Errors
    ///
    /// Fails if it is of another kind, or if its end is missing.
    pub fn new(file: &'a [u8]) -> Result<Self, ModifierError> {
        let recording = match file.strip_prefix(PC2) {
            Some(rest) => Self::pc2(rest),
            None => Self::mdd(file),
        };
        let recording = recording.filter(|it| it.vertices > 0 && it.images > 0);
        let message = "the file is damaged, or is neither MDD nor PC2";
        recording.ok_or_else(|| ModifierError::new(message))
    }

    /// Reads a PC2 file: its version, how many vertices it has, its first image, the time between two images,
    /// how many images it has, then the places.
    ///
    /// # Arguments
    ///
    /// * `file` - What comes after the name of the format.
    fn pc2(file: &'a [u8]) -> Option<Self> {
        const START: usize = 5 * NUMBER;
        let number = |index: usize| {
            let bytes = file.get(index * NUMBER..)?.first_chunk()?;
            usize::try_from(i32::from_le_bytes(*bytes)).ok()
        };
        Self::with_places(file.get(START..)?, number(1)?, number(4)?, false)
    }

    /// Reads a MDD file: how many images and vertices it has, the moment of each image, then the places.
    ///
    /// # Arguments
    ///
    /// * `file` - What is in it.
    fn mdd(file: &'a [u8]) -> Option<Self> {
        let number = |index: usize| {
            let bytes = file.get(index * NUMBER..)?.first_chunk()?;
            usize::try_from(i32::from_be_bytes(*bytes)).ok()
        };
        let (images, vertices) = (number(0)?, number(1)?);
        Self::with_places(file.get((2 + images) * NUMBER..)?, vertices, images, true)
    }

    /// `None` if some places are missing.
    ///
    /// # Arguments
    ///
    /// * `places` - The end of the file.
    /// * `vertices` - How many there are.
    /// * `images` - How many there are.
    /// * `is_big_endian` - Whether the first byte of a number is the one that counts the most.
    fn with_places(
        places: &'a [u8],
        vertices: usize,
        images: usize,
        is_big_endian: bool,
    ) -> Option<Self> {
        let size = vertices.checked_mul(images)?.checked_mul(PLACE)?;
        Some(Self {
            places: places.get(..size)?,
            vertices,
            images,
            is_big_endian,
        })
    }

    /// How many vertices the mesh has.
    pub fn vertices(&self) -> usize {
        self.vertices
    }

    /// Where a vertex is.
    ///
    /// # Arguments
    ///
    /// * `image` - The image, from 0. It can be between two.
    /// * `vertex` - The number of the vertex.
    pub fn place(&self, image: f32, vertex: usize) -> Vec3 {
        let last = self.images - 1;
        let image = image.clamp(0.0, last as f32);
        let before = (image as usize).min(last);
        let [one, other] = [before, (before + 1).min(last)].map(|image| self.at(image, vertex));
        one.lerp(other, image.fract())
    }

    /// Where a vertex is in an image.
    ///
    /// # Arguments
    ///
    /// * `image` - The number of the image.
    /// * `vertex` - The number of the vertex.
    fn at(&self, image: usize, vertex: usize) -> Vec3 {
        let start = (image * self.vertices + vertex) * PLACE;
        let numbers = self.places[start..start + PLACE].as_chunks::<NUMBER>().0;
        Vec3::from_array([0, 1, 2].map(|axis| match self.is_big_endian {
            true => f32::from_be_bytes(numbers[axis]),
            false => f32::from_le_bytes(numbers[axis]),
        }))
    }
}
