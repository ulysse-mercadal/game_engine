use crate::Pixels;
use crate::cover::{Cover, UvTriangle};
use glam::{BVec2, IVec2};
use scene_types::Wrap;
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
        let mut followers = followers(cover, sources, margin);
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
/// * `cover` - The size of the image, and how it goes on out of its borders.
/// * `sources` - The pixel that each one follows, itself if it is shown, or `u32::MAX`.
/// * `margin` - How far to go, in pixels.
fn followers(cover: Cover, mut sources: Vec<u32>, margin: u32) -> Vec<(u32, u32)> {
    let border = border(cover, &sources);
    let mut waiting: VecDeque<_> = border.map(|index| (index, 0)).collect();
    let mut followers = Vec::new();
    while let Some((index, distance)) = waiting.pop_front() {
        let source = sources[index as usize];
        for next in around(cover, index) {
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
/// * `cover` - The size of the image, and how it goes on out of its borders.
/// * `sources` - The pixel that each one follows, itself if it is shown, or `u32::MAX`.
fn border(cover: Cover, sources: &[u32]) -> impl Iterator<Item = u32> {
    let [width, height] = cover.size.to_array().map(|side| side as usize);
    let is_free = |index: usize| sources.get(index) == Some(&u32::MAX);
    let is_shown = move |index: &usize| !is_free(*index);
    let is_beside = move |index: &usize| {
        let near = [
            index.wrapping_sub(width),
            index.wrapping_sub(1),
            index + 1,
            index + width,
        ];
        let is_first_or_last = |place: usize, count: usize| place == 0 || place + 1 == count;
        let is_on_edge =
            is_first_or_last(index % width, width) || is_first_or_last(index / width, height);
        near.into_iter().any(is_free)
            || is_on_edge && around(cover, *index as u32).any(|next| is_free(next as usize))
    };
    let border = (0..sources.len()).filter(is_shown).filter(is_beside);
    border.map(|index| index as u32)
}

/// The sides first, which are closer than the corners. When the image is repeated, those on the
/// other side of it are beside too, since pixels are blended across its borders.
///
/// # Arguments
///
/// * `cover` - The size of the image, and how it goes on out of its borders.
/// * `index` - The number of the pixel, row by row from the top.
fn around(cover: Cover, index: u32) -> impl Iterator<Item = u32> {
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
    let width = cover.size.x;
    let size = cover.size.as_ivec2();
    let is_repeated = BVec2::from(cover.wrap.map(|wrap| wrap == Wrap::Repeat));
    let pixel = IVec2::new((index % width) as i32, (index / width) as i32);
    let next = STEPS.into_iter().map(move |step| {
        let next = pixel + IVec2::from(step);
        IVec2::select(is_repeated, next.rem_euclid(size), next)
    });
    let last = size - 1;
    let next = next.filter(move |it| it.cmpge(IVec2::ZERO).all() && it.cmple(last).all());
    next.map(move |it| it.y as u32 * width + it.x as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{UVec2, Vec2};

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

    /// The triangle shows the pixels 5 to 7, and the first ones are after them.
    #[test]
    fn the_border_goes_on_at_the_other_side_of_a_repeated_image() {
        let corners = [[0.625, 0.0], [1.0, 0.0], [1.0, 20.0]].map(Vec2::from);
        let followers = |wrap| {
            let size = UVec2::new(8, 1);
            let cover = Cover {
                size,
                wrap: [wrap, Wrap::Clamp],
            };
            Seams::new(cover, [UvTriangle(corners)], 2).followers
        };
        assert_eq!(followers(Wrap::Clamp), [(5, 3), (5, 4)]);
        assert_eq!(followers(Wrap::Mirror), [(5, 3), (5, 4)]);
        assert_eq!(followers(Wrap::Repeat), [(5, 3), (5, 4), (7, 0), (7, 1)]);
    }

    #[test]
    fn an_image_that_is_all_shown_has_no_border() {
        let cover = Cover {
            size: UVec2::new(8, 8),
            wrap: [Wrap::Repeat; 2],
        };
        let corners = [[0.0, 0.0], [90.0, 0.0], [0.0, 90.0]].map(Vec2::from);
        let seams = Seams::new(cover, [UvTriangle(corners)], 2);
        assert_eq!(seams, Seams::default());
    }

    #[test]
    fn a_long_strip_of_the_image_has_a_border() {
        let cover = Cover {
            size: UVec2::splat(64),
            wrap: [Wrap::Repeat; 2],
        };
        let corners = [[0.0, 0.0], [500.0, 0.0], [0.0, 0.1]].map(Vec2::from);
        assert_ne!(
            Seams::new(cover, [UvTriangle(corners)], 2),
            Seams::default()
        );
    }
}
