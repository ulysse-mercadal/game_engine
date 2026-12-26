use glam::Vec3;

/// Under this, the light of a color follows its number in a straight line.
const STRAIGHT: f32 = 0.04045;

/// The light of a color as it is written for a screen.
///
/// # Arguments
///
/// * `color` - Its red, its green and its blue.
pub fn light_of(color: [u8; 3]) -> Vec3 {
    let light = color.map(|value| match f32::from(value) / 255.0 {
        low if low <= STRAIGHT => low / 12.92,
        value => ((value + 0.055) / 1.055).powf(2.4),
    });
    light.into()
}

/// The color of some light, as it is written for a screen. What is brighter than white becomes white.
///
/// # Arguments
///
/// * `light` - Its red, its green and its blue, from 0 to 1.
pub fn color_of(light: Vec3) -> [u8; 3] {
    let color = light.to_array().map(|light| match light {
        low if low <= STRAIGHT / 12.92 => low * 12.92,
        light => 1.055 * light.powf(1.0 / 2.4) - 0.055,
    });
    color.map(|value| (value * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_comes_back_from_its_light() {
        for value in 0..=255 {
            let color = [value, 255 - value, value / 2];
            assert_eq!(color_of(light_of(color)), color);
        }
        assert_eq!(light_of([255; 3]), Vec3::ONE);
        assert_eq!(color_of(Vec3::new(-1.0, 2.0, 0.5)), [0, 255, 188]);
    }
}
