use glam::Vec3;

/// How a surface reacts to light. It says nothing about how it is drawn, so that it
/// works with every render mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Linear, as all colors here.
    pub color: Vec3,
    /// From 0, a perfect mirror, to 1.
    pub roughness: f32,
    /// 0 for most things, 1 for metals.
    pub metallic: f32,
    /// Light that the surface gives by itself.
    pub emission: Vec3,
    /// Also draws the triangles seen from behind.
    pub double_sided: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            roughness: 0.5,
            metallic: 0.0,
            emission: Vec3::ZERO,
            double_sided: false,
        }
    }
}

engine_api::asset!(Material, "scene.material");
