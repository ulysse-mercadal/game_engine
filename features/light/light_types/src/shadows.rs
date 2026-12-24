use bevy_reflect::Reflect;

/// The shadows of a light.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct Shadows {
    /// Whether the light is stopped by objects.
    pub is_on: bool,
    pub quality: ShadowQuality,
    /// How blurry their edges are, from 0 to 1.
    pub softness: f32,
}

/// How precise a shadow is. If there is not enough room for every light, the most
/// precise ones lose some of it.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShadowQuality {
    Low,
    #[default]
    Medium,
    High,
}

impl Default for Shadows {
    fn default() -> Self {
        Self {
            is_on: true,
            quality: ShadowQuality::default(),
            softness: 0.35,
        }
    }
}
