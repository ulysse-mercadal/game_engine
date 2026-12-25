use crate::Pixels;
use crate::cover::{Cover, UvTriangle};
use glam::{IVec2, UVec2};
use std::collections::VecDeque;

/// The pixels around the parts of an image that a model shows. They get the color of the
/// closest one that it shows, or the edges would keep the old color where pixels are blended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seams {
    /// Each pixel that is shown, with one that follows it. Sorted.
    followers: Vec<(u32, u32)>,
}

impl Seams {
    /// Finds the pixels around what a model shows, that follow the closest one that is shown.
    /// There are none if the whole image is shown.
    ///
    /// # Arguments
    ///
    /// * `cover` - The size of the image, and how it goes on out of its borders.
    /// * `triangles` - Those of the model.
    /// * `margin` - How far they go, in pixels.
    pub fn new(cover: Cover, triangles: impl IntoIterator<Item = UvTriangle>, margin: u32) -> Self {
        let count = (cover.size.x * cover.size.y) as usize;
        let mut sources = vec![u32::MAX; count];
        let mut free = count;
        for triangle in triangles {
            if cover.is_whole(&triangle) {
                return Self::default();
            }
            cover.visit(&triangle, |index, _| {
                let source = &mut sources[index as usize];
                free -= usize::from(*source == u32::MAX);
                *source = index;
            });
            if free == 0 {
                return Self::default();
            }
        }
        let mut followers = followers(cover.size, sources, margin);
        followers.sort_unstable();
        Self { followers }
    }

    /// Copies a pixel that changed to those that follow it.
    ///
    /// # Arguments
    ///
    /// * `pixels` - The colors of the image.
    /// * `index` - The number of the pixel that changed.
    /// * `changed` - Gets the number of each pixel that follows it.
    pub fn spread(&self, pixels: &mut Pixels, index: u32, mut changed: impl FnMut(u32)) {
        let start = self
            .followers
            .partition_point(|(source, _)| *source < index);
        let followers = self.followers[start..].iter();
        for (_, follower) in followers.take_while(|(source, _)| *source == index) {
            pixels.copy(index, *follower);
            changed(*follower);
        }
    }
}

/// Gives the closest pixel that is shown to each of those around, starting from the border.
///
/// # Arguments
///
/// * `size` - In pixels.
/// * `sources` - The pixel that each one follows, itself if it is shown, or `u32::MAX`.
/// * `margin` - How far to go, in pixels.
fn followers(size: UVec2, mut sources: Vec<u32>, margin: u32) -> Vec<(u32, u32)> {
    let border = border(&sources, size.x as usize);
    let mut waiting: VecDeque<_> = border.map(|index| (index, 0)).collect();
    let mut followers = Vec::new();
    while let Some((index, distance)) = waiting.pop_front() {
        let source = sources[index as usize];
        for next in around(size, index) {
            if sources[next as usize] != u32::MAX {
                continue;
            }
            sources[next as usize] = source;
            followers.push((source, next));
            if distance + 1 < margin {
                waiting.push_back((next, distance + 1));
            }
        }
    }
    followers
}

/// The pixels that are shown, except those that are far from the others. The first pixel of a row
/// is taken for a neighbor of the last one of the row above, which only adds some that are not
/// needed.
///
/// # Arguments
///
/// * `sources` - The pixel that each one follows, itself if it is shown, or `u32::MAX`.
/// * `width` - The width of the image, in pixels.
fn border(sources: &[u32], width: usize) -> impl Iterator<Item = u32> {
    let is_free = |index: usize| sources.get(index) == Some(&u32::MAX);
    let is_shown = move |index: &usize| !is_free(*index);
    let is_beside = move |index: &usize| {
        let near = [
            index.wrapping_sub(width),
            index.wrapping_sub(1),
            index + 1,
            index + width,
        ];
        near.into_iter().any(is_free)
    };
    let border = (0..sources.len()).filter(is_shown).filter(is_beside);
    border.map(|index| index as u32)
}

/// The sides first, which are closer than the corners.
///
/// # Arguments
///
/// * `size` - In pixels.
/// * `index` - The number of the pixel, row by row from the top.
fn around(size: UVec2, index: u32) -> impl Iterator<Item = u32> {
    const STEPS: [[i32; 2]; 8] = [
        [-1, 0],
        [1, 0],
        [0, -1],
        [0, 1],
        [-1, -1],
        [1, -1],
        [-1, 1],
        [1, 1],
    ];
    let pixel = IVec2::new((index % size.x) as i32, (index / size.x) as i32);
    let next = STEPS.into_iter().map(move |step| pixel + IVec2::from(step));
    let last = size.as_ivec2() - 1;
    let next = next.filter(move |it| it.cmpge(IVec2::ZERO).all() && it.cmple(last).all());
    next.map(move |it| it.y as u32 * size.x + it.x as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;
    use scene_types::Wrap;

    /// The triangle shows the pixels 2 to 4.
    #[test]
    fn the_border_follows_the_closest_pixel() {
        let cover = Cover {
            size: UVec2::new(8, 1),
            wrap: [Wrap::Clamp; 2],
        };
        let corners = [[0.25, 0.0], [0.625, 0.0], [0.625, 20.0]].map(Vec2::from);
        let seams = Seams::new(cover, [UvTriangle(corners)], 2);
        assert_eq!(seams.followers, [(2, 0), (2, 1), (4, 5), (4, 6)]);

        let mut pixels = Pixels::new([8, 1], (0..32).collect());
        let mut changed = Vec::new();
        seams.spread(&mut pixels, 4, |index| changed.push(index));
        assert_eq!(changed, [5, 6]);
        assert_eq!(pixels.bytes()[24..28], [16, 17, 18, 19]);
        assert_eq!(pixels.bytes()[28..], [28, 29, 30, 31]);
    }

    #[test]
    fn an_image_that_is_repeated_has_no_border() {
        let cover = Cover {
            size: UVec2::new(8, 8),
            wrap: [Wrap::Repeat; 2],
        };
        let corners = [[0.0, 0.0], [90.0, 0.0], [0.0, 90.0]].map(Vec2::from);
        let seams = Seams::new(cover, [UvTriangle(corners)], 2);
        assert_eq!(seams, Seams::default());
    }
}
