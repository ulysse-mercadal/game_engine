//! Formulas of the W3C, with those that only change the opacity.
//! See <https://www.w3.org/TR/compositing-1/#blending>.

use glam::{BVec3, Vec3, Vec4};
use paint_editor_types::BlendMode;
use paint_types::Blend;

/// The way that only makes what is transparent more opaque.
const ADD_ALPHA: &str = "brushes.add_alpha";

/// Every way to mix colors, in the order of the menu.
pub fn all() -> impl Iterator<Item = BlendMode> {
    let all: [(&'static str, &'static str, Blend); 21] = [
        ("brushes.mix", "Mix", mix),
        ("brushes.darken", "Darken", |a, b, amount| {
            toward(a, b, amount, Vec3::min)
        }),
        ("brushes.multiply", "Multiply", |a, b, amount| {
            toward(a, b, amount, |a, b| a * b)
        }),
        ("brushes.color_burn", "Color burn", |a, b, amount| {
            toward(a, b, amount, color_burn)
        }),
        ("brushes.lighten", "Lighten", |a, b, amount| {
            toward(a, b, amount, Vec3::max)
        }),
        ("brushes.screen", "Screen", |a, b, amount| {
            toward(a, b, amount, screen)
        }),
        ("brushes.color_dodge", "Color dodge", |a, b, amount| {
            toward(a, b, amount, color_dodge)
        }),
        ("brushes.add", "Add", |a, b, amount| {
            toward(a, b, amount, |a, b| a + b)
        }),
        ("brushes.overlay", "Overlay", |a, b, amount| {
            toward(a, b, amount, |a, b| hard_light(b, a))
        }),
        ("brushes.soft_light", "Soft light", |a, b, amount| {
            toward(a, b, amount, soft_light)
        }),
        ("brushes.hard_light", "Hard light", |a, b, amount| {
            toward(a, b, amount, hard_light)
        }),
        ("brushes.difference", "Difference", |a, b, amount| {
            toward(a, b, amount, |a, b| (a - b).abs())
        }),
        ("brushes.exclusion", "Exclusion", |a, b, amount| {
            toward(a, b, amount, |a, b| a + b - 2.0 * a * b)
        }),
        ("brushes.subtract", "Subtract", |a, b, amount| {
            toward(a, b, amount, |a, b| a - b)
        }),
        ("brushes.divide", "Divide", |a, b, amount| {
            toward(a, b, amount, |a, b| a / b.max(DARK))
        }),
        ("brushes.hue", "Hue", |a, b, amount| {
            toward(a, b, amount, |a, b| {
                with_light(with_saturation(b, saturation(a)), light(a))
            })
        }),
        ("brushes.saturation", "Saturation", |a, b, amount| {
            toward(a, b, amount, |a, b| {
                with_light(with_saturation(a, saturation(b)), light(a))
            })
        }),
        ("brushes.color", "Color", |a, b, amount| {
            toward(a, b, amount, |a, b| with_light(b, light(a)))
        }),
        ("brushes.light", "Luminosity", |a, b, amount| {
            toward(a, b, amount, |a, b| with_light(a, light(b)))
        }),
        (
            "brushes.erase_alpha",
            "Erase alpha",
            |under, over, amount| under.truncate().extend(under.w * (1.0 - amount * over.w)),
        ),
        (ADD_ALPHA, "Add alpha", |under, over, amount| {
            under
                .truncate()
                .extend(under.w + (1.0 - under.w) * amount * over.w)
        }),
    ];
    (0..).zip(all).map(|(order, (id, label, blend))| BlendMode {
        id,
        label,
        order,
        changes_color: id != ADD_ALPHA,
        blend,
    })
}

/// Nothing is divided by less than this.
const DARK: Vec3 = Vec3::splat(1e-4);

/// Puts a color over another one, which may be transparent. The color of what is transparent only
/// matters when it shows again, so it is kept.
///
/// # Arguments
///
/// * `under` - The color that is there.
/// * `over` - The color that comes over it.
/// * `amount` - How much of the new color to put, from 0 to 1.
fn mix(under: Vec4, over: Vec4, amount: f32) -> Vec4 {
    let alpha = under.w + (over.w - under.w) * amount;
    if alpha <= 0.0 {
        return under;
    }
    let color = under.truncate() * under.w * (1.0 - amount) + over.truncate() * over.w * amount;
    (color / alpha).extend(alpha)
}

/// Goes toward a color made of two others. The opacity stays the same.
///
/// # Arguments
///
/// * `under` - The color that is there.
/// * `over` - The color that comes over it.
/// * `amount` - How much of the new color to put, from 0 to 1.
/// * `blend` - Gives the color to go toward, from both.
fn toward(under: Vec4, over: Vec4, amount: f32, blend: fn(Vec3, Vec3) -> Vec3) -> Vec4 {
    let color = under.truncate();
    let new = blend(color, over.truncate()).clamp(Vec3::ZERO, Vec3::ONE);
    color.lerp(new, amount * over.w).extend(under.w)
}

/// Makes lighter, as two lamps on the same wall.
///
/// # Arguments
///
/// * `under` - The color that is there.
/// * `over` - The color that comes over it.
fn screen(under: Vec3, over: Vec3) -> Vec3 {
    under + over - under * over
}

/// Makes darker, with more contrast.
///
/// # Arguments
///
/// * `under` - The color that is there.
/// * `over` - The color that comes over it.
fn color_burn(under: Vec3, over: Vec3) -> Vec3 {
    let burnt = Vec3::ONE - (Vec3::ONE - under) / over.max(DARK);
    Vec3::select(under.cmpge(Vec3::ONE), Vec3::ONE, burnt)
}

/// Makes lighter, with more contrast.
///
/// # Arguments
///
/// * `under` - The color that is there.
/// * `over` - The color that comes over it.
fn color_dodge(under: Vec3, over: Vec3) -> Vec3 {
    let dodged = under / (Vec3::ONE - over).max(DARK);
    Vec3::select(under.cmple(Vec3::ZERO), Vec3::ZERO, dodged)
}

/// Makes lighter or darker, as the new color is light or dark.
///
/// # Arguments
///
/// * `under` - The color that is there.
/// * `over` - The color that comes over it.
fn hard_light(under: Vec3, over: Vec3) -> Vec3 {
    let is_dark: BVec3 = over.cmple(Vec3::splat(0.5));
    let bright = screen(under, 2.0 * over - Vec3::ONE);
    Vec3::select(is_dark, under * 2.0 * over, bright)
}

/// The same as hard light, but softer.
///
/// # Arguments
///
/// * `under` - The color that is there.
/// * `over` - The color that comes over it.
fn soft_light(under: Vec3, over: Vec3) -> Vec3 {
    let root = under.map(f32::sqrt);
    let curve = ((16.0 * under - 12.0) * under + 4.0) * under;
    let curve = Vec3::select(under.cmple(Vec3::splat(0.25)), curve, root);
    let part = 2.0 * over - Vec3::ONE;
    let dark = under + part * under * (Vec3::ONE - under);
    let bright = under + part * (curve - under);
    Vec3::select(over.cmple(Vec3::splat(0.5)), dark, bright)
}

/// How light a color looks, from 0 to 1.
///
/// # Arguments
///
/// * `color` - Red, green and blue.
fn light(color: Vec3) -> f32 {
    color.dot(Vec3::new(0.3, 0.59, 0.11))
}

/// How far a color is from gray, from 0 to 1.
///
/// # Arguments
///
/// * `color` - Red, green and blue.
fn saturation(color: Vec3) -> f32 {
    color.max_element() - color.min_element()
}

/// The same color, lighter or darker.
///
/// # Arguments
///
/// * `color` - Red, green and blue.
/// * `wanted` - How light it has to look, from 0 to 1.
fn with_light(color: Vec3, wanted: f32) -> Vec3 {
    let color = color + (wanted - light(color));
    let gray = Vec3::splat(light(color));
    let (low, high) = (color.min_element(), color.max_element());
    if low < 0.0 {
        return gray + (color - gray) * gray / (gray - low);
    }
    if high > 1.0 {
        return gray + (color - gray) * (1.0 - gray) / (high - gray);
    }
    color
}

/// The same color, closer to gray or further from it.
///
/// # Arguments
///
/// * `color` - Red, green and blue.
/// * `wanted` - How far from gray it has to be, from 0 to 1.
fn with_saturation(color: Vec3, wanted: f32) -> Vec3 {
    let current = saturation(color);
    match current > 0.0 {
        true => (color - color.min_element()) * wanted / current,
        false => Vec3::ZERO,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNDER: Vec4 = Vec4::new(0.2, 0.6, 0.9, 1.0);
    const OVER: Vec4 = Vec4::new(0.8, 0.3, 0.1, 1.0);

    /// Mixes two colors.
    ///
    /// # Arguments
    ///
    /// * `id` - The way to mix them.
    /// * `under` - The color that is there.
    /// * `over` - The color that comes over it.
    /// * `amount` - How much of the new color to put, from 0 to 1.
    fn blend(id: &str, under: Vec4, over: Vec4, amount: f32) -> Vec4 {
        let mode = all().find(|it| it.id == id).unwrap();
        (mode.blend)(under, over, amount)
    }

    /// Whether a color is the one that is expected, without the errors of rounding.
    ///
    /// # Arguments
    ///
    /// * `found` - The color to check.
    /// * `expected` - What it should be.
    fn is_close(found: Vec4, expected: [f32; 4]) {
        let expected = Vec4::from(expected);
        assert!(found.abs_diff_eq(expected, 1e-3), "{found} {expected}");
    }

    #[test]
    fn colors_are_mixed_as_expected() {
        is_close(
            blend("brushes.mix", UNDER, OVER, 0.5),
            [0.5, 0.45, 0.5, 1.0],
        );
        is_close(
            blend("brushes.multiply", UNDER, OVER, 1.0),
            [0.16, 0.18, 0.09, 1.0],
        );
        is_close(
            blend("brushes.screen", UNDER, OVER, 1.0),
            [0.84, 0.72, 0.91, 1.0],
        );
        is_close(
            blend("brushes.overlay", UNDER, OVER, 1.0),
            [0.32, 0.44, 0.82, 1.0],
        );
        is_close(blend("brushes.add", UNDER, OVER, 1.0), [1.0, 0.9, 1.0, 1.0]);
        is_close(
            blend("brushes.subtract", UNDER, OVER, 0.5),
            [0.1, 0.45, 0.85, 1.0],
        );
    }

    #[test]
    fn colors_keep_the_light_that_they_should() {
        for id in ["brushes.hue", "brushes.saturation", "brushes.color"] {
            let new = blend(id, UNDER, OVER, 1.0).truncate();
            assert!((light(new) - light(UNDER.truncate())).abs() < 1e-3, "{id}");
        }
        let new = blend("brushes.light", UNDER, OVER, 1.0).truncate();
        assert!((light(new) - light(OVER.truncate())).abs() < 1e-3);
    }

    #[test]
    fn paint_covers_what_is_transparent() {
        let nothing = Vec4::new(1.0, 1.0, 1.0, 0.0);
        is_close(
            blend("brushes.mix", nothing, OVER, 0.25),
            [0.8, 0.3, 0.1, 0.25],
        );
        is_close(
            blend("brushes.erase_alpha", UNDER, OVER, 0.25),
            [0.2, 0.6, 0.9, 0.75],
        );
        is_close(
            blend("brushes.add_alpha", nothing, OVER, 0.25),
            [1.0, 1.0, 1.0, 0.25],
        );
    }

    #[test]
    fn every_mode_is_right_with_any_color() {
        let levels = [0.0, 0.25, 0.5, 1.0];
        let colors: Vec<_> = levels
            .iter()
            .flat_map(|x| levels.map(|y| Vec4::new(*x, y, 1.0 - x, y)))
            .collect();
        for BlendMode { id, blend, .. } in all() {
            for (under, over) in colors
                .iter()
                .flat_map(|a| colors.iter().map(move |b| (*a, *b)))
            {
                let same = blend(under, over, 0.0);
                assert!(same.abs_diff_eq(under, 1e-5), "{id}: {under} {same}");
                let new = blend(under, over, 1.0);
                let is_color =
                    new.cmpge(Vec4::splat(-1e-4)).all() && new.cmple(Vec4::splat(1.0001)).all();
                assert!(is_color, "{id}: {under} {over} {new}");
            }
        }
    }
}
