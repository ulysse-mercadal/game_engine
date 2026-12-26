/// How much light the values of an image are, or the values themselves if they are not colors.
pub struct Tones {
    is_color: bool,
    /// For each value of a byte.
    light: [f32; 256],
}

impl Tones {
    /// Those of an image.
    ///
    /// # Arguments
    ///
    /// * `is_color` - Whether it holds colors, and not plain numbers.
    pub fn new(is_color: bool) -> Self {
        let light = std::array::from_fn(|value| {
            let value = value as f32 / 255.0;
            match is_color {
                true if value > 0.04045 => ((value + 0.055) / 1.055).powf(2.4),
                true => value / 12.92,
                false => value,
            }
        });
        Self { is_color, light }
    }

    /// The byte for some light.
    ///
    /// # Arguments
    ///
    /// * `light` - The light, from 0 to 1.
    fn byte(&self, light: f32) -> u8 {
        let value = match self.is_color {
            true if light > 0.0031308 => light.powf(1.0 / 2.4) * 1.055 - 0.055,
            true => light * 12.92,
            false => light,
        };
        (value * 255.0).round() as u8
    }
}

/// The two pixels that a smaller image reads along a side, and how much of the second one it takes.
#[derive(Clone, Copy)]
struct Between {
    pixels: [usize; 2],
    share: f32,
}

/// Makes an image smaller, like the shader that does it on the card.
///
/// # Arguments
///
/// * `pixels` - Red, green, blue and alpha, row by row from the top.
/// * `from` - Width and height.
/// * `to` - The new ones.
/// * `tones` - What the values mean.
pub fn shrink(pixels: &[u8], from: [u32; 2], to: [u32; 2], tones: &Tones) -> Vec<u8> {
    let [columns, rows] = [0, 1].map(|axis| read_along(from[axis], to[axis]));
    let width = from[0] as usize;
    let mut smaller = Vec::with_capacity(columns.len() * rows.len() * 4);
    for row in &rows {
        for column in &columns {
            let channel = |channel: usize| {
                let value = |x: usize, y: usize| pixels[(y * width + x) * 4 + channel];
                let is_alpha = channel == 3;
                let read = |x, y| match is_alpha {
                    true => f32::from(value(x, y)) / 255.0,
                    false => tones.light[usize::from(value(x, y))],
                };
                let [left, right] = column.pixels;
                let along = |y| mix(read(left, y), read(right, y), column.share);
                let light = mix(along(row.pixels[0]), along(row.pixels[1]), row.share);
                match is_alpha {
                    true => (light * 255.0).round() as u8,
                    false => tones.byte(light),
                }
            };
            smaller.extend([0, 1, 2, 3].map(channel));
        }
    }
    smaller
}

/// What each pixel of a smaller image reads along a side.
///
/// # Arguments
///
/// * `from` - How many pixels there are.
/// * `to` - How many there will be.
fn read_along(from: u32, to: u32) -> Vec<Between> {
    let all = (0..to).map(|pixel| {
        let place = (pixel as f32 + 0.5) * from as f32 / to as f32 - 0.5;
        let first = place.max(0.0) as u32;
        Between {
            pixels: [first, first + 1].map(|it| it.min(from - 1) as usize),
            share: place.max(0.0).fract(),
        }
    });
    all.collect()
}

/// Something between two values.
///
/// # Arguments
///
/// * `a` - The first one.
/// * `b` - The second one.
/// * `share` - How much of the second one, from 0 to 1.
fn mix(a: f32, b: f32, share: f32) -> f32 {
    a + (b - a) * share
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_average_of_the_light() {
        let pixels = [[0, 0, 0, 0], [255; 4], [255; 4], [0, 0, 0, 0]];
        let shrunk =
            |is_color| shrink(pixels.as_flattened(), [2, 2], [1, 1], &Tones::new(is_color));
        assert_eq!(shrunk(false), [128; 4]);
        assert_eq!(shrunk(true), [188, 188, 188, 128]);
    }

    #[test]
    fn an_odd_side_keeps_its_middle() {
        let pixels = [[10; 4], [20; 4], [90; 4]];
        let shrunk = shrink(pixels.as_flattened(), [3, 1], [1, 1], &Tones::new(false));
        assert_eq!(shrunk, [20; 4]);
    }

    #[test]
    fn every_byte_stays_the_same() {
        let tones = Tones::new(true);
        let changed = (0..=255).filter(|byte| tones.byte(tones.light[usize::from(*byte)]) != *byte);
        assert_eq!(changed.count(), 0);
    }
}
