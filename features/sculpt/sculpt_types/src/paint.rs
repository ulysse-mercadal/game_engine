use crate::dab::Dab;
use glam::{Vec3, Vec4};
use paint_types::Blend;
use std::iter::Sum;
use std::ops::{Add, Mul};

/// The [part of a stroke](Dab::share) that is for each time that a brush paints, for its flow to be the one that comes.
const USUAL_SHARE: f32 = 0.2;

/// Where the color of a vertex goes where the brush is the strongest.
pub type ColorEffect = fn(&ColorSample, &Dab) -> Toward;

/// What a brush lays on the surface each time that it touches it.
pub type PaintEffect = fn(&PaintInput) -> Laid;

/// A vertex whose color changes. Each color is as [`names::COLOR`](edit_mesh_types::names::COLOR) says.
#[derive(Clone, Copy, Debug)]
pub struct ColorSample<'a> {
    pub now: Vec4,
    /// Where each neighbor is from it, with its color.
    pub around: &'a [(Vec3, Vec4)],
}

/// A color to go to.
#[derive(Clone, Copy, Debug, Default)]
pub struct Toward {
    pub color: Vec4,
    /// The part of the way to go, from 0 to 1.
    pub part: f32,
}

/// The color that the user paints with.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    /// As light.
    pub color: Vec3,
    /// How it goes with what is below. It gets light, and not what is written for a screen.
    pub blend: Blend,
}

/// What a brush knows when it lays paint.
#[derive(Clone, Copy, Debug)]
pub struct PaintInput<'a> {
    /// The color that the user chose, that hides all that is below.
    pub chosen: Vec4,
    /// The mean of what is below the brush.
    pub below: Vec4,
    /// What it took along the last time, or what is below if this is the first one.
    pub taken: Vec4,
    pub dab: &'a Dab,
}

/// The paint that a brush lays on the surface.
#[derive(Clone, Copy, Debug, Default)]
pub struct Laid {
    pub color: Vec4,
    /// What it [takes along](PaintInput::taken).
    pub taken: Vec4,
    /// How much of the paint comes each time, from 0 to 1, if the brush touches the surface as often as usual.
    pub flow: f32,
}

/// The paint of a stroke on a vertex. It never covers more than the strength of the brush, however often it comes back.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Coat {
    /// Already multiplied by how much it covers.
    color: Vec4,
    cover: f32,
}

impl Paint {
    /// White that covers what is below.
    pub const WHITE: Self = Self {
        color: Vec3::ONE,
        blend: Vec4::lerp,
    };

    /// The color of a vertex below some paint.
    ///
    /// # Arguments
    ///
    /// * `below` - What was there.
    /// * `coat` - The paint.
    /// * `strength` - The most that it can cover, from 0 to 1.
    pub(crate) fn over(&self, below: Vec4, coat: Coat, strength: f32) -> Vec4 {
        let color = coat.color / coat.cover.max(f32::MIN_POSITIVE);
        let amount = coat.cover * strength;
        if amount == 0.0 {
            return below;
        }
        let mixed = (self.blend)(seen(below), seen(color), amount);
        if mixed.w < 1.0 {
            return below * mixed.w;
        }
        let covered = below.w + (color.w - below.w) * amount;
        let needed = 1.0 - mixed.truncate().min_element();
        let covered = covered.max(needed);
        valid((mixed.truncate() - Vec3::splat(1.0 - covered)).extend(covered))
    }
}

impl Default for Paint {
    fn default() -> Self {
        Self::WHITE
    }
}

impl Laid {
    /// What it lays where the brush is the strongest. More comes each time if the brush touches the surface less often, for
    /// a stroke to cover as much.
    ///
    /// # Arguments
    ///
    /// * `share` - See [`Dab::share`].
    pub(crate) fn coat(&self, share: f32) -> Coat {
        let cover = 1.0 - (1.0 - self.flow).powf(share / USUAL_SHARE);
        Coat {
            color: self.color * cover,
            cover,
        }
    }
}

impl Toward {
    /// The same, for all the sides of the symmetry to be mixed.
    pub(crate) fn coat(&self) -> Coat {
        Coat {
            color: self.color * self.part,
            cover: self.part,
        }
    }
}

impl Coat {
    /// A color once this one is over it.
    ///
    /// # Arguments
    ///
    /// * `below` - The color.
    pub fn over(self, below: Vec4) -> Vec4 {
        valid(below * (1.0 - self.cover) + self.color)
    }

    /// The paint once some more comes over it.
    ///
    /// # Arguments
    ///
    /// * `next` - What comes.
    pub fn below(self, next: Self) -> Self {
        self * (1.0 - next.cover) + next
    }
}

impl Add for Coat {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            color: self.color + other.color,
            cover: self.cover + other.cover,
        }
    }
}

impl Mul<f32> for Coat {
    type Output = Self;

    fn mul(self, share: f32) -> Self {
        Self {
            color: self.color * share,
            cover: self.cover * share,
        }
    }
}

impl Sum for Coat {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), Self::add)
    }
}

/// The closest color that a mesh can have: it gives no more light than what it covers.
///
/// # Arguments
///
/// * `color` - The color.
fn valid(color: Vec4) -> Vec4 {
    let cover = color.w.clamp(0.0, 1.0);
    let light = color.truncate().clamp(Vec3::ZERO, Vec3::splat(cover));
    light.extend(cover)
}

/// What a color makes of a white material.
///
/// # Arguments
///
/// * `color` - The color, as in a mesh.
fn seen(color: Vec4) -> Vec4 {
    (color.truncate() + Vec3::splat(1.0 - color.w)).extend(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Vec4 = Vec4::new(1.0, 0.0, 0.0, 1.0);

    /// Some paint.
    ///
    /// # Arguments
    ///
    /// * `cover` - How much it covers.
    fn red(cover: f32) -> Coat {
        Coat {
            color: RED * cover,
            cover,
        }
    }

    #[test]
    fn paint_covers_what_is_below_little_by_little() {
        let paint = Paint::default();
        let half = paint.over(Vec4::ZERO, red(0.5), 1.0);
        assert!(half.distance(RED * 0.5) < 1e-6, "{half}");
        let twice = red(0.5).below(red(0.5));
        assert_eq!(twice.cover, 0.75);
        let all = paint.over(Vec4::W, red(1.0), 0.5);
        assert!(all.distance(Vec4::new(0.5, 0.0, 0.0, 1.0)) < 1e-6, "{all}");
    }

    /// Even if the paint only covers a part of it.
    #[test]
    fn a_blend_that_darkens_keeps_what_is_black() {
        let paint = Paint {
            blend: |under, over, amount| under.lerp(under * over, amount),
            ..Paint::default()
        };
        for cover in [0.0, 0.5, 1.0] {
            let color = Vec4::W * cover;
            let coat = Coat { color, cover: 1.0 };
            assert_eq!(paint.over(Vec4::W, coat, 1.0), Vec4::W);
        }
    }

    #[test]
    fn a_blend_sees_the_material_where_nothing_was_painted() {
        let blend: Blend = |under, over, amount| under.lerp(under * over, amount);
        let paint = Paint {
            blend,
            ..Paint::default()
        };
        let color = paint.over(Vec4::ZERO, red(1.0), 1.0);
        assert!(color.distance(RED) < 1e-6, "{color}");
        let erase: Blend = |under, over, amount| under * (1.0 - amount * over.w);
        let paint = Paint {
            blend: erase,
            ..Paint::default()
        };
        assert_eq!(paint.over(RED, red(1.0), 0.25), RED * 0.75);
    }
}
