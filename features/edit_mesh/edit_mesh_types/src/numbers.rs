//! Lists of numbers in a file, four bytes each, the lowest first.

use crate::EditMeshError;

/// The bytes that are written so far.
#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    /// Adds whole numbers at the end.
    ///
    /// # Arguments
    ///
    /// * `values` - The numbers, in the order that they are read back.
    pub fn integers(&mut self, values: impl Iterator<Item = u32>) {
        self.0.extend(values.flat_map(u32::to_le_bytes));
    }

    /// Adds numbers at the end, exactly as they are.
    ///
    /// # Arguments
    ///
    /// * `values` - The numbers, in the order that they are read back.
    pub fn floats(&mut self, values: impl Iterator<Item = f32>) {
        self.0.extend(values.flat_map(f32::to_le_bytes));
    }
}

/// What is left to read. Nothing is allocated for more than what the file has.
pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    /// Takes the next bytes.
    ///
    /// # Arguments
    ///
    /// * `count` - How many bytes to take.
    ///
    /// # Errors
    ///
    /// Fails if there are not enough bytes left.
    pub fn bytes(&mut self, count: usize) -> Result<&'a [u8], EditMeshError> {
        let parts = self.0.split_at_checked(count);
        let (bytes, rest) = parts.ok_or_else(|| damaged("the end is missing"))?;
        self.0 = rest;
        Ok(bytes)
    }

    /// Takes a single whole number.
    ///
    /// # Errors
    ///
    /// Fails if there are not enough bytes left.
    pub fn integer(&mut self) -> Result<u32, EditMeshError> {
        Ok(self.integers(1)?[0])
    }

    /// Takes whole numbers.
    ///
    /// # Arguments
    ///
    /// * `count` - How many numbers to take.
    ///
    /// # Errors
    ///
    /// Fails if there are not enough bytes left.
    pub fn integers(&mut self, count: usize) -> Result<Vec<u32>, EditMeshError> {
        Ok(self.numbers(count)?.map(u32::from_le_bytes).collect())
    }

    /// Takes numbers.
    ///
    /// # Arguments
    ///
    /// * `count` - How many numbers to take.
    ///
    /// # Errors
    ///
    /// Fails if there are not enough bytes left.
    pub fn floats(&mut self, count: usize) -> Result<Vec<f32>, EditMeshError> {
        Ok(self.numbers(count)?.map(f32::from_le_bytes).collect())
    }

    /// Takes groups of `N` numbers.
    ///
    /// # Arguments
    ///
    /// * `count` - How many groups to take.
    ///
    /// # Errors
    ///
    /// Fails if there are not enough bytes left.
    pub fn vectors<const N: usize>(
        &mut self,
        count: usize,
    ) -> Result<Vec<[f32; N]>, EditMeshError> {
        let values = self.floats(count.saturating_mul(N))?;
        Ok(values.as_chunks::<N>().0.to_vec())
    }

    /// Takes the bytes of numbers.
    ///
    /// # Arguments
    ///
    /// * `count` - How many numbers to take.
    fn numbers(
        &mut self,
        count: usize,
    ) -> Result<impl Iterator<Item = [u8; 4]> + 'a, EditMeshError> {
        let bytes = self.bytes(count.saturating_mul(4))?;
        Ok(bytes.as_chunks::<4>().0.iter().copied())
    }
}

/// The error for a file whose content makes no sense.
///
/// # Arguments
///
/// * `why` - What is wrong with it.
pub(crate) fn damaged(why: &str) -> EditMeshError {
    EditMeshError::Damaged(why.to_owned())
}
