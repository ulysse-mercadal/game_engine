use glam::{Mat3, Vec3};

/// Between which the curve below is right.
const LIMITS: [f32; 2] = [1000.0, 15000.0];

/// Linear color of something so hot that it shines. They all look as bright. The
/// reddest ones are out of reach of a screen, so they are only the closest that it can
/// show.
///
/// # Arguments
///
/// * `kelvins` - How hot it is: 1900 for a candle, 6500 for the light of the day. Below 1000 or above 15000, the color is that of the closest limit.
pub fn temperature_color(kelvins: f32) -> Vec3 {
    let [lowest, highest] = LIMITS;
    let [x, y] = chromaticity(kelvins.clamp(lowest, highest));
    let bright = Vec3::new(x / y, 1.0, (1.0 - x - y) / y);
    (TO_SRGB * bright).max(Vec3::ZERO)
}

/// Place of a black body in the CIE 1931 diagram, from the formula of Krystek (1985).
///
/// # Arguments
///
/// * `kelvins` - How hot it is.
fn chromaticity(kelvins: f32) -> [f32; 2] {
    let t = kelvins;
    let u = (0.860_117_76 + 1.541_182_5e-4 * t + 1.286_412e-7 * t * t)
        / (1.0 + 8.424_202e-4 * t + 7.081_451_6e-7 * t * t);
    let v = (0.317_398_73 + 4.228_062_5e-5 * t + 4.204_816_9e-8 * t * t)
        / (1.0 - 2.897_418_2e-5 * t + 1.614_560_5e-7 * t * t);
    let sum = 2.0 * u - 8.0 * v + 4.0;
    [3.0 * u / sum, 2.0 * v / sum]
}

/// From CIE XYZ.
const TO_SRGB: Mat3 = Mat3::from_cols(
    Vec3::new(3.240_454_2, -0.969_266, 0.055_643_4),
    Vec3::new(-1.537_138_5, 1.876_010_8, -0.204_025_9),
    Vec3::new(-0.498_531_4, 0.041_556, 1.057_225_2),
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_goes_from_red_to_blue() {
        let [candle, day, sky] = [1900.0, 6500.0, 12000.0].map(temperature_color);
        assert!(candle.x > candle.y && candle.y > candle.z, "{candle}");
        assert!(day.distance(Vec3::ONE) < 0.1, "{day}");
        assert!(sky.z > sky.y && sky.y > sky.x, "{sky}");
        assert_eq!(temperature_color(0.0), temperature_color(1000.0));
    }

    #[test]
    fn every_temperature_is_as_bright() {
        let brightness = Vec3::new(0.2126, 0.7152, 0.0722);
        for kelvins in [2500.0, 4000.0, 6500.0, 10000.0] {
            let color = temperature_color(kelvins);
            assert!((color.dot(brightness) - 1.0).abs() < 0.02, "{color}");
        }
    }
}
