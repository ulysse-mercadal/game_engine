//! Ways to go from a key to the next one that follow a formula instead of handles.

use animation_types::{Easing, Interpolation, Interpolations, Segment};
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Default)]
struct EasingPlugin;

export_plugin!(EasingPlugin);

impl LogicPlugin for EasingPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("easing", env!("CARGO_PKG_VERSION")).depends_on("animation")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        for (order, formula) in FORMULAS.iter().enumerate() {
            let order = FIRST_ORDER + order as i32;
            registrar.provide::<Interpolations>(Box::new(Eased { formula, order }));
        }
    }
}

/// After those of the plugin `animation`.
const FIRST_ORDER: i32 = 10;

/// A way to start slowly. The other easings are the same, turned around.
struct Formula {
    id: &'static str,
    label: &'static str,
    group: &'static str,
    /// What [`Easing::Auto`] stands for.
    easing: Easing,
    /// From 0 to 1, for a progress from 0 to 1.
    start: fn(f32) -> f32,
}

const SMOOTH: &str = "Easing";
/// These go past the keys.
const LIVELY: &str = "Dynamic effects";

const FORMULAS: [Formula; 10] = [
    smooth("sine", "Sinusoidal", |x| 1.0 - (x * FRAC_PI_2).cos()),
    smooth("quadratic", "Quadratic", |x| x.powi(2)),
    smooth("cubic", "Cubic", |x| x.powi(3)),
    smooth("quartic", "Quartic", |x| x.powi(4)),
    smooth("quintic", "Quintic", |x| x.powi(5)),
    smooth("exponential", "Exponential", exponential),
    smooth("circular", "Circular", |x| 1.0 - (1.0 - x * x).sqrt()),
    lively("back", "Back", back),
    lively("bounce", "Bounce", |x| 1.0 - bounce(1.0 - x)),
    lively("elastic", "Elastic", elastic),
];

/// An interpolation that gets faster and faster, without going back.
///
/// # Arguments
///
/// * `id` - Its id in the files.
/// * `label` - Its name for the user.
/// * `start` - The formula, from 0 to 1.
const fn smooth(id: &'static str, label: &'static str, start: fn(f32) -> f32) -> Formula {
    Formula {
        id,
        label,
        group: SMOOTH,
        easing: Easing::In,
        start,
    }
}

/// An interpolation that goes back or past its goal.
///
/// # Arguments
///
/// * `id` - Its id in the files.
/// * `label` - Its name for the user.
/// * `start` - The formula, from 0 to 1.
const fn lively(id: &'static str, label: &'static str, start: fn(f32) -> f32) -> Formula {
    Formula {
        id,
        label,
        group: LIVELY,
        easing: Easing::Out,
        start,
    }
}

/// Twice as fast at each tenth of the way, without the small step that the formula
/// alone has at 0.
///
/// # Arguments
///
/// * `x` - How far it is, from 0 to 1.
fn exponential(x: f32) -> f32 {
    const SMALLEST: f32 = 1.0 / 1024.0;
    ((x * 10.0 - 10.0).exp2() - SMALLEST) / (1.0 - SMALLEST)
}

/// Goes a tenth of the way backwards first.
///
/// # Arguments
///
/// * `x` - How far it is, from 0 to 1.
fn back(x: f32) -> f32 {
    const PULL: f32 = 1.70158;
    x * x * ((PULL + 1.0) * x - PULL)
}

/// A ball that falls on 1. Each bounce is a parabola, a quarter as high as the one before.
///
/// # Arguments
///
/// * `x` - How far it is, from 0 to 1.
fn bounce(x: f32) -> f32 {
    /// With all the bounces, a fall lasts that many times as long as half of the first one.
    const LENGTH: f32 = 2.75;
    const STEEPNESS: f32 = LENGTH * LENGTH;
    /// The middle of each parabola, and its lowest value.
    const BOUNCES: [(f32, f32); 4] = [(0.0, 0.0), (1.5, 0.75), (2.25, 0.9375), (2.625, 0.984375)];
    let heights =
        BOUNCES.map(|(middle, lowest)| STEEPNESS * (x - middle / LENGTH).powi(2) + lowest);
    heights.into_iter().fold(f32::INFINITY, f32::min).min(1.0)
}

/// A spring that swings more and more.
///
/// # Arguments
///
/// * `x` - How far it is, from 0 to 1.
fn elastic(x: f32) -> f32 {
    const PERIOD: f32 = 0.3;
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let since_end = x - 1.0;
    -(since_end * 10.0).exp2() * ((since_end - PERIOD / 4.0) * TAU / PERIOD).sin()
}

struct Eased {
    formula: &'static Formula,
    order: i32,
}

impl Interpolation for Eased {
    fn id(&self) -> &'static str {
        self.formula.id
    }

    fn label(&self) -> &'static str {
        self.formula.label
    }

    fn group(&self) -> &'static str {
        self.formula.group
    }

    fn order(&self) -> i32 {
        self.order
    }

    fn has_easing(&self) -> bool {
        true
    }

    fn value(&self, segment: &Segment, frame: f32) -> f32 {
        let easing = match segment.easing {
            Easing::Auto => self.formula.easing,
            easing => easing,
        };
        segment.at(ease(self.formula.start, easing, segment.progress(frame)))
    }
}

/// Applies a formula at the start, at the end, or on both sides.
///
/// # Arguments
///
/// * `start` - The formula, from 0 to 1.
/// * `easing` - Where to apply it.
/// * `x` - How far it is, from 0 to 1.
fn ease(start: fn(f32) -> f32, easing: Easing, x: f32) -> f32 {
    match easing {
        Easing::Auto | Easing::In => start(x),
        Easing::Out => 1.0 - start(1.0 - x),
        Easing::InOut if x < 0.5 => start(x * 2.0) / 2.0,
        Easing::InOut => 1.0 - start(2.0 - x * 2.0) / 2.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_formula_goes_from_one_key_to_the_other() {
        for formula in &FORMULAS {
            for easing in [Easing::In, Easing::Out, Easing::InOut] {
                let ease = |x| ease(formula.start, easing, x);
                assert!(ease(0.0).abs() < 1e-4, "{} {easing:?}", formula.id);
                assert!((ease(1.0) - 1.0).abs() < 1e-4, "{} {easing:?}", formula.id);
                let steps = (0..1000).map(|step| step as f32 / 1000.0);
                let jumps = steps.map(|x| (ease(x + 0.001) - ease(x)).abs());
                let largest = jumps.fold(0.0, f32::max);
                assert!(largest < 0.05, "{} jumps by {largest}", formula.id);
            }
        }
    }

    #[test]
    fn the_easing_chooses_the_slow_end() {
        let quadratic = &FORMULAS[1];
        assert_eq!(ease(quadratic.start, Easing::In, 0.5), 0.25);
        assert_eq!(ease(quadratic.start, Easing::Out, 0.5), 0.75);
        assert_eq!(ease(quadratic.start, Easing::InOut, 0.5), 0.5);
    }
}
