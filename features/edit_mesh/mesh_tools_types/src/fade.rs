use bevy_reflect::Reflect;

/// How something gets weaker away from its center.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fade {
    /// Slowly at the center and at the end.
    #[default]
    Smooth,
    /// Slowly at the center, then suddenly, like the side of a ball.
    Round,
    /// Always as fast.
    Linear,
    /// Fast at the center, then slowly.
    Sharp,
    /// Slowly, then suddenly at the end.
    Root,
    /// A little slower than a line, then faster.
    InverseSquare,
    /// Not at all, until the end.
    Constant,
}

impl Fade {
    /// Every one of them.
    pub const ALL: [Self; 7] = [
        Self::Smooth,
        Self::Round,
        Self::Root,
        Self::InverseSquare,
        Self::Sharp,
        Self::Linear,
        Self::Constant,
    ];

    /// How strong something is, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `distance` - How far from the center.
    /// * `radius` - Where nothing is left.
    pub fn at(self, distance: f32, radius: f32) -> f32 {
        if distance >= radius {
            return 0.0;
        }
        let near = (1.0 - distance / radius).clamp(0.0, 1.0);
        match self {
            Self::Smooth => near * near * (3.0 - 2.0 * near),
            Self::Round => (near * (2.0 - near)).sqrt(),
            Self::Linear => near,
            Self::Sharp => near * near,
            Self::Root => near.sqrt(),
            Self::InverseSquare => near * (2.0 - near),
            Self::Constant => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_fades_between_the_center_and_the_radius() {
        let gentle = [
            Fade::Smooth,
            Fade::Round,
            Fade::Linear,
            Fade::Sharp,
            Fade::Root,
            Fade::InverseSquare,
        ];
        for fade in gentle {
            assert_eq!([fade.at(0.0, 2.0), fade.at(2.0, 2.0)], [1.0, 0.0]);
            let middle = fade.at(1.0, 2.0);
            assert!(middle > 0.2 && middle < 0.9, "{fade:?} {middle}");
        }
        assert_eq!(Fade::Constant.at(1.9, 2.0), 1.0);
        assert_eq!(Fade::Constant.at(2.0, 2.0), 0.0);
        assert_eq!(Fade::Smooth.at(0.0, 0.0), 0.0);
    }
}
