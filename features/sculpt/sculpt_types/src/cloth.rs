use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;

/// How a brush moves cloth. The rest of the cloth follows what it touches, and folds in place of stretching.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClothDrive {
    /// Its effect is how much speed it gives to a vertex.
    Push,
    /// Its effect says how far a vertex goes from where it was at the start, which pulls it there. This is for a brush that
    /// always holds [what it touched at the start](crate::Reach::Start).
    Hold,
    /// The cloth gets larger where it touches it, or smaller if its strength is below 0. Its effect is not used.
    Grow,
}

/// What cloth is made of, and how much of it moves.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
#[reflect(Default)]
pub struct ClothFeel {
    /// The heavier it is, the less a [push](ClothDrive::Push) moves it. Above 0. The rest does not count it.
    pub mass: f32,
    /// The part of its speed that it loses each time that it moves, from 0 to 1.
    pub damping: f32,
    /// How much it comes back to its first shape, from 0 to 1.
    pub memory: f32,
    /// Which part of the surface moves.
    pub area: ClothArea,
    /// How far from the brush it moves, in radiuses of the brush.
    pub reach: f32,
    /// The part of this distance, from its end, where it moves less and less, from 0 to 1.
    pub softness: f32,
    /// Whether the open borders of the mesh stay in place.
    pub pins_border: bool,
}

/// Which part of a surface moves as cloth.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[reflect(Default)]
pub enum ClothArea {
    /// What is around the brush, wherever it goes.
    #[default]
    Brush,
    /// What was around the first place of the brush.
    Start,
    /// All the surface.
    Whole,
}

impl Default for ClothFeel {
    fn default() -> Self {
        Self::USUAL
    }
}

impl ClothFeel {
    /// What the user finds first.
    pub const USUAL: Self = Self {
        mass: 1.0,
        damping: 0.3,
        memory: 0.0,
        area: ClothArea::Brush,
        reach: 2.5,
        softness: 0.75,
        pins_border: false,
    };

    /// The smallest and the largest mass.
    pub const MASSES: [f32; 2] = [0.1, 10.0];

    /// The shortest and the longest reach.
    pub const REACHES: [f32; 2] = [1.0, 10.0];

    /// Whether all its numbers are ones that it can have.
    pub fn is_valid(&self) -> bool {
        let is_within = |value: f32, [least, most]: [f32; 2]| (least..=most).contains(&value);
        let mut parts = [self.damping, self.memory, self.softness].into_iter();
        parts.all(|part| is_within(part, [0.0, 1.0]))
            && is_within(self.mass, Self::MASSES)
            && is_within(self.reach, Self::REACHES)
    }

    /// How far from a brush the cloth moves.
    ///
    /// # Arguments
    ///
    /// * `radius` - The size of the brush.
    pub(crate) fn distance(&self, radius: f32) -> f32 {
        match self.area {
            ClothArea::Whole => f32::INFINITY,
            ClothArea::Brush | ClothArea::Start => radius * self.reach,
        }
    }

    /// How much the cloth can move somewhere, from 0 to 1.
    ///
    /// # Arguments
    ///
    /// * `distance` - How far it is from the brush.
    /// * `radius` - The size of the brush.
    pub(crate) fn freedom(&self, distance: f32, radius: f32) -> f32 {
        let end = self.distance(radius);
        let soft = end * self.softness;
        if distance >= end {
            return 0.0;
        }
        if end == f32::INFINITY || distance <= end - soft {
            return 1.0;
        }
        let left = (end - distance) / soft;
        left * left * (3.0 - 2.0 * left)
    }
}
