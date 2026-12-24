use render_api::wgpu::{AddressMode, FilterMode, TextureFormat};
use serde::Deserialize;
use std::collections::BTreeMap;

/// What a pipeline file can say about a shader.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Path of the WGSL file.
    pub shader: String,
    /// By name. An output that is not here has the size of the final image.
    #[serde(default)]
    pub outputs: BTreeMap<String, OutputSettings>,
    /// By name of variable. A sampler that is not here blends pixels and stops at the
    /// border.
    #[serde(default)]
    pub samplers: BTreeMap<String, SamplerSettings>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputSettings {
    /// `rgba16float` if the shader writes decimal numbers.
    pub format: Option<TextureFormat>,
    /// Input whose size and format are used, instead of the ones of the final image.
    pub like: Option<String>,
    /// Multiplies the size.
    pub scale: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SamplerSettings {
    pub filter: Filter,
    pub wrap: Wrap,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    #[default]
    Linear,
    Nearest,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wrap {
    #[default]
    Clamp,
    Repeat,
    Mirror,
}

impl From<Filter> for FilterMode {
    fn from(filter: Filter) -> Self {
        match filter {
            Filter::Linear => Self::Linear,
            Filter::Nearest => Self::Nearest,
        }
    }
}

impl From<Wrap> for AddressMode {
    fn from(wrap: Wrap) -> Self {
        match wrap {
            Wrap::Clamp => Self::ClampToEdge,
            Wrap::Repeat => Self::Repeat,
            Wrap::Mirror => Self::MirrorRepeat,
        }
    }
}
