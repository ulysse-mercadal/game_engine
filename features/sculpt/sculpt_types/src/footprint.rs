use crate::dab::{Dab, DabPlace};
use crate::places::Zone;
use glam::{Vec2, Vec3};

/// What a brush touches around its center.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Footprint {
    /// What is in a ball.
    #[default]
    Ball,
    /// What the user sees in a circle, however far it is.
    Circle,
    /// What is in a square that follows the way of the brush. Its corners are as round as this, from 0 to 1.
    Square(f32),
    /// A ball that is larger than the brush by this factor. The effect has to get weaker by itself, so that the falloff
    /// is not used.
    Wide(f32),
}

impl Footprint {
    /// Where a brush may touch something.
    ///
    /// # Arguments
    ///
    /// * `dab` - Where it is.
    pub(crate) fn zone(self, dab: &Dab) -> Zone {
        let DabPlace {
            center,
            radius,
            view,
            ..
        } = dab.place;
        let ball = |factor: f32| Zone::Ball {
            center,
            radius: radius * factor,
        };
        match self {
            Self::Ball => ball(1.0),
            Self::Wide(factor) => ball(factor),
            Self::Square(_) => ball(3f32.sqrt()),
            Self::Circle => Zone::Line {
                point: center,
                direction: view.normalize_or(dab.normal),
                radius,
            },
        }
    }

    /// Where a brush makes the triangles as large as the user wants.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
    pub(crate) fn refined(self, place: &DabPlace) -> Zone {
        let (center, radius) = (place.center, place.radius);
        match self {
            Self::Circle if place.view != Vec3::ZERO => Zone::Line {
                point: center,
                direction: place.view.normalize(),
                radius,
            },
            _ => Zone::Ball { center, radius },
        }
    }

    /// How far a point is from the center, 1 being the border.
    ///
    /// # Arguments
    ///
    /// * `dab` - Where the brush is.
    /// * `point` - The point.
    pub(crate) fn distance(self, dab: &Dab, point: Vec3) -> f32 {
        let offset = (point - dab.place.center) / dab.place.radius.max(f32::MIN_POSITIVE);
        match self {
            Self::Ball => offset.length(),
            Self::Wide(factor) => offset.length() / factor,
            Self::Circle => {
                let axis = dab.place.view.normalize_or(dab.normal);
                (offset - axis * offset.dot(axis)).length()
            }
            Self::Square(roundness) => {
                let place = Vec2::new(offset.dot(dab.ahead), offset.dot(dab.left())).abs();
                let flat = 1.0 - roundness.clamp(0.0, 1.0);
                let corner = (place - flat).max(Vec2::ZERO);
                let side = match corner == Vec2::ZERO {
                    true => place.max_element(),
                    false => flat + corner.length(),
                };
                side.max(offset.dot(dab.normal).abs())
            }
        }
    }
}
