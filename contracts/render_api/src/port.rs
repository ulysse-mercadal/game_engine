use wgpu::{TextureFormat, TextureSampleType, TextureUsages};

/// Something a node reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputPort {
    pub name: String,
    pub kind: InputKind,
    /// The node also works when nothing is linked to it.
    pub optional: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    Texture(TextureKind),
    Buffer,
}

/// What a shader gets when it reads a texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureKind {
    Float,
    Depth,
    Int,
    Uint,
}

impl TextureKind {
    /// Whether an input of this kind can read a texture of another one. A depth can
    /// also be read as a plain number, but not filtered.
    ///
    /// # Arguments
    ///
    /// * `texture` - Kind of the texture.
    pub fn accepts(self, texture: Self) -> bool {
        self == texture || (self, texture) == (Self::Float, Self::Depth)
    }

    /// What a shader gets when it reads a texture of this format.
    ///
    /// # Arguments
    ///
    /// * `format` - Format of the texture.
    pub fn of(format: TextureFormat) -> Self {
        if format.has_depth_aspect() {
            return Self::Depth;
        }
        match format.sample_type(None, None) {
            Some(TextureSampleType::Sint) => Self::Int,
            Some(TextureSampleType::Uint) => Self::Uint,
            _ => Self::Float,
        }
    }
}

/// Something a node writes.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputPort {
    pub name: String,
    pub content: Output,
}

impl OutputPort {
    /// A texture as large as the image, that a render pass draws in.
    ///
    /// # Arguments
    ///
    /// * `name` - Name of the port.
    /// * `format` - Format of the texture.
    pub fn attachment(name: &str, format: TextureFormat) -> Self {
        Self {
            name: name.to_owned(),
            content: Output::Texture(TextureDesc {
                format: Format::Exact(format),
                size: Size::Viewport { scale: 1.0 },
                write: TextureWrite::Attachment,
            }),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    /// A texture whose content is undefined until the node writes it.
    Texture(TextureDesc),
    /// A buffer whose content is undefined until the node writes it.
    Buffer(BufferDesc),
    /// The texture or buffer linked to an input, changed in place. Passes that
    /// read it as it was before are run first.
    Updated { input: String, write: TextureWrite },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextureDesc {
    pub format: Format,
    pub size: Size,
    pub write: TextureWrite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Format {
    Exact(TextureFormat),
    /// Same as the texture linked to an input.
    Input(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Size {
    /// A fraction of the final image.
    Viewport {
        scale: f32,
    },
    /// A fraction of the texture linked to an input.
    Input {
        input: String,
        scale: f32,
    },
    Exact {
        width: u32,
        height: u32,
    },
}

/// How a pass writes a texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureWrite {
    Attachment,
    /// From a shader, usually a compute shader.
    Storage,
}

impl TextureWrite {
    /// What wgpu has to know when it creates the texture.
    pub fn usage(self) -> TextureUsages {
        match self {
            Self::Attachment => TextureUsages::RENDER_ATTACHMENT,
            Self::Storage => TextureUsages::STORAGE_BINDING,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferDesc {
    /// In bytes, a multiple of 4.
    pub size: u64,
}
