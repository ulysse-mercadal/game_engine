use crate::NetworkError;

/// Writes numbers next to each other, with only the bits that they need.
#[derive(Clone, Debug, Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    /// Bits used in the last byte, 0 if it is full.
    used: u32,
}

impl BitWriter {
    /// Writes the lowest bits of a number, lowest first.
    ///
    /// # Arguments
    ///
    /// * `value` - The number.
    /// * `bits` - How many bits, at most 64.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `bits` is more than 64.
    pub fn write(&mut self, value: u64, bits: u32) {
        let mut done = 0;
        while done < bits {
            if self.used == 0 {
                self.bytes.push(0);
            }
            let count = (8 - self.used).min(bits - done);
            let part = (value >> done) & ((1 << count) - 1);
            if let Some(last) = self.bytes.last_mut() {
                *last |= (part as u8) << self.used;
            }
            self.used = (self.used + count) % 8;
            done += count;
        }
    }

    /// Small numbers take less room: 7 bits for each byte, and one that tells if others follow.
    ///
    /// # Arguments
    ///
    /// * `value` - The number.
    pub fn write_small(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.write(value & 0x7f | 0x80, 8);
            value >>= 7;
        }
        self.write(value, 8);
    }

    /// Writes bytes, with their number first.
    ///
    /// # Arguments
    ///
    /// * `bytes` - The bytes.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_small(bytes.len() as u64);
        for byte in bytes {
            self.write(u64::from(*byte), 8);
        }
    }

    /// How many bits were written.
    pub fn size(&self) -> usize {
        match self.used {
            0 => self.bytes.len() * 8,
            used => (self.bytes.len() - 1) * 8 + used as usize,
        }
    }

    /// The last byte is completed with zeros.
    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// Reads what a [`BitWriter`] wrote. The bytes come from the network, so they can be anything.
#[derive(Clone, Debug)]
pub struct BitReader<'a> {
    bytes: &'a [u8],
    /// In bits.
    position: usize,
}

impl<'a> BitReader<'a> {
    /// Starts at the first bit.
    ///
    /// # Arguments
    ///
    /// * `bytes` - What [`BitWriter::finish`] gave.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    /// Reads what [`BitWriter::write`] wrote.
    ///
    /// # Arguments
    ///
    /// * `bits` - How many bits, at most 64.
    ///
    /// # Errors
    ///
    /// Fails if there are not enough bits left, or if `bits` is more than 64.
    pub fn read(&mut self, bits: u32) -> Result<u64, NetworkError> {
        if bits > 64 || self.remaining() < bits as usize {
            return Err(NetworkError::new("the data ends too early"));
        }
        let (mut value, mut done) = (0, 0);
        while done < bits {
            let used = (self.position % 8) as u32;
            let count = (8 - used).min(bits - done);
            let byte = u64::from(self.bytes[self.position / 8]);
            value |= ((byte >> used) & ((1 << count) - 1)) << done;
            self.position += count as usize;
            done += count;
        }
        Ok(value)
    }

    /// Reads what [`BitWriter::write_small`] wrote.
    ///
    /// # Errors
    ///
    /// Fails if the data ends too early, or if the number has more than 64 bits.
    pub fn read_small(&mut self) -> Result<u64, NetworkError> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.read(8)?;
            let part = byte & 0x7f;
            if (part << shift) >> shift != part {
                break;
            }
            value |= part << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(NetworkError::new("a number is too large"))
    }

    /// Reads what [`BitWriter::write_bytes`] wrote. Their number is checked before
    /// memory is taken for them.
    ///
    /// # Errors
    ///
    /// Fails if the data ends too early, or if their number has more than 64 bits.
    pub fn read_bytes(&mut self) -> Result<Vec<u8>, NetworkError> {
        let count = self.read_small()? as usize;
        if count > self.remaining() / 8 {
            return Err(NetworkError::new("the data ends too early"));
        }
        (0..count).map(|_| Ok(self.read(8)? as u8)).collect()
    }

    /// In bits. Up to 7 of them only complete the last byte.
    pub fn remaining(&self) -> usize {
        self.bytes.len() * 8 - self.position
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_only_take_the_bits_that_they_need() {
        let mut writer = BitWriter::default();
        let numbers = [(1, 1), (5, 3), (1000, 10), (u64::MAX, 64), (0, 2), (77, 7)];
        for (value, bits) in numbers {
            writer.write(value, bits);
        }
        let bytes = writer.finish();
        assert_eq!(bytes.len(), 87_usize.div_ceil(8));
        let mut reader = BitReader::new(&bytes);
        for (value, bits) in numbers {
            assert_eq!(reader.read(bits), Ok(value));
        }
        assert_eq!(reader.remaining(), 1);
        assert!(reader.read(2).is_err());
    }

    #[test]
    fn small_numbers_and_bytes_come_back() {
        let numbers = [0, 1, 127, 128, 300, u64::from(u32::MAX), u64::MAX];
        let mut writer = BitWriter::default();
        writer.write(1, 1);
        for number in numbers {
            writer.write_small(number);
        }
        writer.write_bytes(b"hello");
        let bytes = writer.finish();
        let mut reader = BitReader::new(&bytes);
        assert_eq!(reader.read(1), Ok(1));
        for number in numbers {
            assert_eq!(reader.read_small(), Ok(number));
        }
        assert_eq!(reader.read_bytes(), Ok(b"hello".to_vec()));
    }

    /// The first bytes announce a lot more than there is.
    #[test]
    fn wrong_data_is_refused() {
        let bytes = [0xff, 0xff, 0xff, 0x7f, 1];
        assert!(BitReader::new(&bytes).read_bytes().is_err());
        assert!(BitReader::new(&[0xff; 20]).read_small().is_err());
        assert!(BitReader::new(&[0x80]).read_small().is_err());
    }
}
