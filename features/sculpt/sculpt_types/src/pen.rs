use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;

/// The smallest part of the size of a brush, however softly the user pushes the pen.
const SMALLEST: f32 = 0.05;

/// What gets weaker when the user pushes a pen softly. Nothing changes with a mouse.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub struct PenUse {
    /// How much the brush does.
    pub strength: bool,
    /// How large it is.
    pub radius: bool,
    /// How much it smooths what it touches.
    pub smoothing: bool,
    /// How large its strongest part is.
    pub hardness: bool,
}

impl PenUse {
    /// The part of what the brush does that is left.
    ///
    /// # Arguments
    ///
    /// * `pressure` - From 0 to 1.
    pub fn force(self, pressure: f32) -> f32 {
        if self.strength { pressure } else { 1.0 }
    }

    /// The part of the size of the brush that is left.
    ///
    /// # Arguments
    ///
    /// * `pressure` - From 0 to 1.
    pub fn radius(self, pressure: f32) -> f32 {
        if self.radius {
            pressure.max(SMALLEST)
        } else {
            1.0
        }
    }
}
