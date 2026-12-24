use glam::Vec3;

/// How a surface reacts to light. It says nothing about how it is drawn, so that it
/// works with every render mode.
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    /// Linear, as all colors here.
    pub color: Vec3,
    /// From 0, a perfect mirror, to 1.
    pub roughness: f32,
    /// 0 for most things, 1 for metals.
    pub metallic: f32,
    /// Light that the surface gives by itself.
    pub emission: Vec3,
    pub opacity: f32,
    /// How much the image of normals counts.
    pub relief: f32,
    /// Nothing is drawn where the opacity is lower. Without it, the whole surface is
    /// drawn.
    pub cutoff: Option<f32>,
    /// Also draws the triangles seen from behind.
    pub double_sided: bool,
    pub images: MaterialImages,
}

/// Names of [`Image`](crate::Image) assets that vary a material over its surface.
/// Each one multiplies the value that the material has for the whole surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialImages {
    /// Color, and opacity in the alpha channel.
    pub color: Option<String>,
    /// Roughness in the green channel, metallic in the blue one.
    pub roughness_metallic: Option<String>,
    /// Direction of the surface: red goes to the right of the image, green to its
    /// top and blue out of the surface.
    pub normal: Option<String>,
    /// Ambient light that reaches the surface, in the red channel.
    pub occlusion: Option<String>,
    pub emission: Option<String>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            roughness: 0.5,
            metallic: 0.0,
            emission: Vec3::ZERO,
            opacity: 1.0,
            relief: 1.0,
            cutoff: None,
            double_sided: false,
            images: MaterialImages::default(),
        }
    }
}

engine_api::asset!(Material, "scene.material");
