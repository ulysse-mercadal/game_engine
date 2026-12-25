use glam::{UVec2, Vec2, Vec4};

/// The pixels of an image, with their colors as on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    size: UVec2,
    bytes: Vec<u8>,
}

impl Pixels {
    /// `bytes` holds red, green, blue and alpha, row by row from the top.
    /// There must be as many as the size asks for.
    ///
    /// # Arguments
    ///
    /// * `size` - In pixels.
    /// * `bytes` - From 0 to 255.
    pub fn new(size: [u32; 2], bytes: Vec<u8>) -> Self {
        let size = UVec2::from(size);
        assert_eq!(bytes.len(), (size.x * size.y) as usize * 4);
        Self { size, bytes }
    }

    /// The size of the image, in pixels.
    pub fn size(&self) -> UVec2 {
        self.size
    }

    /// Red, green, blue and alpha, row by row from the top.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The number of a pixel, row by row from the top.
    ///
    /// # Arguments
    ///
    /// * `pixel` - Its column and its row.
    pub fn index(&self, pixel: UVec2) -> u32 {
        pixel.y * self.size.x + pixel.x
    }

    /// The column and the row of a pixel.
    ///
    /// # Arguments
    ///
    /// * `index` - The number of the pixel, row by row from the top.
    pub fn pixel(&self, index: u32) -> UVec2 {
        UVec2::new(index % self.size.x, index / self.size.x)
    }

    /// The color of a pixel, with levels from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `index` - The number of the pixel, row by row from the top.
    pub fn get(&self, index: u32) -> Vec4 {
        let start = index as usize * 4;
        let bytes: [u8; 4] = self.bytes[start..start + 4].try_into().expect("it has 4");
        Vec4::from(bytes.map(f32::from)) / 255.0
    }

    /// Changes the color of a pixel, for the channels that are asked for only.
    ///
    /// # Arguments
    ///
    /// * `index` - The number of the pixel, row by row from the top.
    /// * `color` - Red, green, blue and alpha, from 0 to 1.
    /// * `channels` - Whether to change each of them.
    pub fn set(&mut self, index: u32, color: Vec4, channels: [bool; 4]) {
        let start = index as usize * 4;
        let new = (color.clamp(Vec4::ZERO, Vec4::ONE) * 255.0).round();
        let bytes = self.bytes[start..start + 4].iter_mut();
        for ((byte, new), is_changed) in bytes.zip(new.to_array()).zip(channels) {
            if is_changed {
                *byte = new as u8;
            }
        }
    }

    /// Gives a pixel the color of another one.
    ///
    /// # Arguments
    ///
    /// * `from` - The number of the pixel to copy.
    /// * `to` - The number of the pixel to change.
    pub fn copy(&mut self, from: u32, to: u32) {
        let start = from as usize * 4;
        self.bytes.copy_within(start..start + 4, to as usize * 4);
    }

    /// The color at a point of the image, between the pixels around it. Out of the image, it is the
    /// one of the border. What is transparent has no color to give.
    ///
    /// # Arguments
    ///
    /// * `point` - In pixels, from the top left of the image.
    pub fn at(&self, point: Vec2) -> Vec4 {
        let point = point - 0.5;
        let low = point.floor();
        let part = point - low;
        let last = self.size.as_ivec2() - 1;
        let near = |x, y| {
            let pixel = (low.as_ivec2() + glam::IVec2::new(x, y)).clamp(glam::IVec2::ZERO, last);
            self.get(self.index(pixel.as_uvec2()))
        };
        mix([
            (near(0, 0), (1.0 - part.x) * (1.0 - part.y)),
            (near(1, 0), part.x * (1.0 - part.y)),
            (near(0, 1), (1.0 - part.x) * part.y),
            (near(1, 1), part.x * part.y),
        ])
    }

    /// Average of the pixels up to this distance.
    ///
    /// # Arguments
    ///
    /// * `pixel` - Its column and its row.
    /// * `distance` - In pixels, on each axis.
    pub fn around(&self, pixel: UVec2, distance: u32) -> Vec4 {
        let low = pixel.saturating_sub(UVec2::splat(distance));
        let high = (pixel + distance).min(self.size - 1);
        let rows = (low.y..=high.y).flat_map(|y| (low.x..=high.x).map(move |x| UVec2::new(x, y)));
        mix(rows.map(|pixel| (self.get(self.index(pixel)), 1.0)))
    }
}

/// Average of colors that count more or less.
///
/// # Arguments
///
/// * `colors` - With how much each one counts.
fn mix(colors: impl IntoIterator<Item = (Vec4, f32)>) -> Vec4 {
    let (mut sum, mut plain, mut weight) = (Vec4::ZERO, Vec4::ZERO, 0.0);
    for (color, amount) in colors {
        sum += (color.truncate() * color.w).extend(color.w) * amount;
        plain += color * amount;
        weight += amount;
    }
    match sum.w > 0.0 {
        true => (sum.truncate() / sum.w).extend(sum.w / weight),
        false => (plain / weight).truncate().extend(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_transparent_gives_no_color() {
        let pixels = Pixels::new([2, 1], vec![255, 0, 0, 255, 0, 255, 0, 0]);
        assert_eq!(
            pixels.at(Vec2::new(0.5, 0.5)),
            Vec4::new(1.0, 0.0, 0.0, 1.0)
        );
        assert_eq!(
            pixels.at(Vec2::new(1.0, 0.5)),
            Vec4::new(1.0, 0.0, 0.0, 0.5)
        );
        let around = pixels.around(UVec2::new(1, 0), 4);
        assert_eq!(around, Vec4::new(1.0, 0.0, 0.0, 0.5));
        assert_eq!(
            pixels.at(Vec2::new(9.0, 0.5)),
            Vec4::new(0.0, 1.0, 0.0, 0.0)
        );
    }

    #[test]
    fn a_channel_can_be_changed_alone() {
        let mut pixels = Pixels::new([1, 1], vec![1, 2, 3, 4]);
        pixels.set(0, Vec4::ONE, [false, true, false, false]);
        assert_eq!(pixels.bytes(), [1, 255, 3, 4]);
    }
}
