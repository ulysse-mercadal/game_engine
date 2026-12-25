use glam::Vec4;
use light_render_types::SHADOWS_RATIO;

/// How many parts the height of the texture is divided in. Every map is a square whose
/// side is a power of 2 of them.
pub const SIDE: u32 = 64;

/// Places squares in the texture that holds every shadow map.
pub struct Atlas;

impl Atlas {
    /// Returns the area of each square, as in
    /// [`ShadowMap`](light_render_types::ShadowMap). Without enough room, the largest
    /// ones are made smaller.
    ///
    /// They are placed from the largest to the smallest, so that each starts where a
    /// square of its size can.
    ///
    /// # Arguments
    ///
    /// * `sizes` - Side of each square, a power of 2, in parts of the height of the texture. The areas are in the same order.
    pub fn pack(mut sizes: Vec<u32>) -> Vec<Vec4> {
        shrink(&mut sizes);
        let mut order: Vec<_> = (0..sizes.len()).collect();
        order.sort_by_key(|index| std::cmp::Reverse(sizes[*index]));
        let mut areas = vec![Vec4::ZERO; sizes.len()];
        let mut used = 0;
        for index in order {
            let size = sizes[index];
            areas[index] = area(used, size);
            used += size * size;
        }
        areas
    }
}

/// Halves the largest squares until they all have room.
///
/// # Arguments
///
/// * `sizes` - Side of each square.
fn shrink(sizes: &mut [u32]) {
    let room = SIDE * SIDE * SHADOWS_RATIO;
    while sizes.iter().map(|size| size * size).sum::<u32>() > room {
        let largest = sizes.iter().copied().max().unwrap_or(0);
        for size in sizes.iter_mut().filter(|size| **size == largest) {
            *size /= 2;
        }
    }
}

/// Where a square is, as in [`ShadowMap`](light_render_types::ShadowMap).
///
/// # Arguments
///
/// * `place` - How many parts are before it, along a curve that fills a square before it goes to the next one, at every scale.
/// * `size` - Side of the square.
fn area(place: u32, size: u32) -> Vec4 {
    let square = place / (SIDE * SIDE);
    let inside = place % (SIDE * SIDE);
    let left = square * SIDE + even_bits(inside);
    let top = even_bits(inside >> 1);
    let [left, top, size] = [left, top, size].map(|side| side as f32 / SIDE as f32);
    let ratio = SHADOWS_RATIO as f32;
    Vec4::new(left / ratio, top, size / ratio, size)
}

/// The bits 0, 2, 4 and so on, next to each other.
///
/// # Arguments
///
/// * `number` - The number that has these bits.
fn even_bits(number: u32) -> u32 {
    (0..16).fold(0, |found, bit| found | (number >> bit & (1 << bit)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether two areas share a part.
    ///
    /// # Arguments
    ///
    /// * `a` - The first area.
    /// * `b` - The second area.
    fn overlap(a: Vec4, b: Vec4) -> bool {
        let apart = |a: f32, size_a: f32, b: f32, size_b: f32| a + size_a <= b || b + size_b <= a;
        !apart(a.x, a.z, b.x, b.z) && !apart(a.y, a.w, b.y, b.w)
    }

    #[test]
    fn maps_never_overlap() {
        for sizes in [
            vec![32, 32, 32, 32, 8, 8, 8, 16, 16, 4, 32],
            vec![32; 40],
            [[16; 20], [32; 20]].concat(),
            vec![],
        ] {
            let areas = Atlas::pack(sizes.clone());
            assert_eq!(areas.len(), sizes.len());
            for (index, area) in areas.iter().enumerate() {
                assert!(area.z > 0.0 && area.x + area.z <= 1.0 && area.y + area.w <= 1.0);
                assert!(!areas[..index].iter().any(|other| overlap(*area, *other)));
            }
        }
    }

    #[test]
    fn only_the_largest_maps_lose_precision() {
        let areas = Atlas::pack([vec![32; 8], vec![4]].concat());
        assert_eq!(areas[0].w, 0.25);
        assert_eq!(areas[8].w, 4.0 / 64.0);
    }
}
