use glam::Vec3;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use scene_types::{Filter, Image, Material, MaterialImages, Transparency, Wrap};
use serde::{Deserialize, Serialize};

/// The only version of the format for now.
const VERSION: u32 = 1;
const JPEG_QUALITY: u8 = 95;

/// Content of a file. What is missing gets the value of a new material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MaterialFile {
    version: u32,
    color: [f32; 3],
    roughness: f32,
    metallic: f32,
    emission: [f32; 3],
    opacity: f32,
    relief: f32,
    occlusion: f32,
    transparency: SavedTransparency,
    double_sided: bool,
    images: SavedImages,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SavedTransparency {
    #[default]
    None,
    Holes(f32),
    Blended,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct SavedImages {
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<SavedImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    roughness_metallic: Option<SavedImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    normal: Option<SavedImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    occlusion: Option<SavedImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    emission: Option<SavedImage>,
}

/// An image file, and what it does not say about itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct SavedImage {
    path: String,
    wrap: [SavedWrap; 2],
    pixelated: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SavedWrap {
    #[default]
    Repeat,
    Mirror,
    Clamp,
}

/// What a material says about an image that it uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageUse {
    /// See [`Image::wrap`].
    pub wrap: [Wrap; 2],
    pub filter: Filter,
}

impl ImageUse {
    /// How an image is used now.
    ///
    /// # Arguments
    ///
    /// * `image` - The image.
    pub fn of(image: &Image) -> Self {
        Self {
            wrap: image.wrap,
            filter: image.filter,
        }
    }
}

impl Default for MaterialFile {
    fn default() -> Self {
        Self::new(&Material::default(), |_| ImageUse::default())
    }
}

impl MaterialFile {
    /// What to save of a material.
    ///
    /// # Arguments
    ///
    /// * `material` - The material.
    /// * `find` - How an image is used, from its name.
    pub fn new(material: &Material, find: impl Fn(&str) -> ImageUse) -> Self {
        let images = &material.images;
        let save = |name: &Option<String>| {
            let path = name.clone()?;
            let ImageUse { wrap, filter } = find(&path);
            Some(SavedImage {
                wrap: wrap.map(save_wrap),
                pixelated: filter == Filter::Pixelated,
                path,
            })
        };
        Self {
            version: VERSION,
            color: material.color.to_array(),
            roughness: material.roughness,
            metallic: material.metallic,
            emission: material.emission.to_array(),
            opacity: material.opacity,
            relief: material.relief,
            occlusion: material.occlusion,
            transparency: match material.transparency {
                Transparency::None => SavedTransparency::None,
                Transparency::Holes(cutoff) => SavedTransparency::Holes(cutoff),
                Transparency::Blended => SavedTransparency::Blended,
            },
            double_sided: material.double_sided,
            images: SavedImages {
                color: save(&images.color),
                roughness_metallic: save(&images.roughness_metallic),
                normal: save(&images.normal),
                occlusion: save(&images.occlusion),
                emission: save(&images.emission),
            },
        }
    }

    /// Reads the content of a file.
    ///
    /// # Arguments
    ///
    /// * `content` - The bytes of the file.
    ///
    /// # Errors
    ///
    /// Fails if it is not a material.
    pub fn parse(content: &[u8]) -> Result<Self, String> {
        let file: Self = serde_json::from_slice(content).map_err(|error| error.to_string())?;
        match file.version {
            VERSION => Ok(file),
            version => Err(format!("version {version} of materials is not known")),
        }
    }

    /// The content of the file.
    ///
    /// # Errors
    ///
    /// Fails if a value cannot be saved.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        Ok((text + "\n").into_bytes())
    }

    /// The material, as the engine uses it.
    pub fn material(&self) -> Material {
        let path = |image: &Option<SavedImage>| image.as_ref().map(|it| it.path.clone());
        Material {
            color: Vec3::from(self.color),
            roughness: self.roughness,
            metallic: self.metallic,
            emission: Vec3::from(self.emission),
            opacity: self.opacity,
            relief: self.relief,
            occlusion: self.occlusion,
            transparency: match self.transparency {
                SavedTransparency::None => Transparency::None,
                SavedTransparency::Holes(cutoff) => Transparency::Holes(cutoff),
                SavedTransparency::Blended => Transparency::Blended,
            },
            double_sided: self.double_sided,
            images: MaterialImages {
                color: path(&self.images.color),
                roughness_metallic: path(&self.images.roughness_metallic),
                normal: path(&self.images.normal),
                occlusion: path(&self.images.occlusion),
                emission: path(&self.images.emission),
            },
        }
    }

    /// The images that it needs, with how they are repeated and smoothed.
    pub fn images(&self) -> impl Iterator<Item = (&str, ImageUse)> {
        let images = &self.images;
        let all = [
            &images.color,
            &images.roughness_metallic,
            &images.normal,
            &images.occlusion,
            &images.emission,
        ];
        all.into_iter().flatten().map(|image| {
            let filter = match image.pixelated {
                true => Filter::Pixelated,
                false => Filter::Smooth,
            };
            let wrap = image.wrap.map(read_wrap);
            (image.path.as_str(), ImageUse { wrap, filter })
        })
    }
}

/// How an image goes on, as it is saved.
///
/// # Arguments
///
/// * `wrap` - How the image goes on out of its borders.
fn save_wrap(wrap: Wrap) -> SavedWrap {
    match wrap {
        Wrap::Repeat => SavedWrap::Repeat,
        Wrap::Mirror => SavedWrap::Mirror,
        Wrap::Clamp => SavedWrap::Clamp,
    }
}

/// How an image goes on, as the engine knows it.
///
/// # Arguments
///
/// * `wrap` - What was saved.
fn read_wrap(wrap: SavedWrap) -> Wrap {
    match wrap {
        SavedWrap::Repeat => Wrap::Repeat,
        SavedWrap::Mirror => Wrap::Mirror,
        SavedWrap::Clamp => Wrap::Clamp,
    }
}

/// Names of the images of a material, each one once.
///
/// # Arguments
///
/// * `images` - Those of the material.
pub fn image_paths(images: &MaterialImages) -> Vec<&str> {
    let all = [
        &images.color,
        &images.roughness_metallic,
        &images.normal,
        &images.occlusion,
        &images.emission,
    ];
    let mut names: Vec<_> = all.into_iter().flatten().map(String::as_str).collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// The content of an image file, in the format that its name asks for. JPEG loses the
/// opacity.
///
/// # Arguments
///
/// * `path` - The file. Its extension gives the format.
/// * `image` - The image.
///
/// # Errors
///
/// Fails if the format is not known, or cannot have this image.
pub fn encode_image(path: &str, image: &Image) -> Result<Vec<u8>, String> {
    let [width, height] = image.size();
    let mut content = Vec::new();
    let is_png = path.to_lowercase().ends_with(".png");
    let written = match is_png {
        true => {
            PngEncoder::new_with_quality(&mut content, CompressionType::Fast, FilterType::Adaptive)
                .write_image(image.pixels(), width, height, ExtendedColorType::Rgba8)
        }
        false => {
            let pixels = image.pixels().chunks_exact(4);
            let opaque: Vec<u8> = pixels.flat_map(|it| [it[0], it[1], it[2]]).collect();
            JpegEncoder::new_with_quality(&mut content, JPEG_QUALITY).write_image(
                &opaque,
                width,
                height,
                ExtendedColorType::Rgb8,
            )
        }
    };
    written.map_err(|error| format!("`{path}`: {error}"))?;
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_api::Assets;
    use import_types::decode_image;

    #[test]
    fn a_material_is_the_same_once_read_again() {
        let mut assets = Assets::default();
        let mut image = Image::filled([2, 2], [10, 20, 30, 40]).unwrap();
        image.wrap = [Wrap::Clamp, Wrap::Mirror];
        image.filter = Filter::Pixelated;
        assets.insert("textures/a.png", image);
        let material = Material {
            color: Vec3::new(0.1, 0.2, 0.3),
            transparency: Transparency::Holes(0.4),
            double_sided: true,
            images: MaterialImages {
                color: Some("textures/a.png".to_owned()),
                normal: Some("gone.png".to_owned()),
                ..MaterialImages::default()
            },
            ..Material::default()
        };
        let file = MaterialFile::new(&material, |name| {
            assets.get(name).map(ImageUse::of).unwrap_or_default()
        });
        let again = MaterialFile::parse(&file.to_bytes().unwrap()).unwrap();
        assert_eq!(again, file);
        assert_eq!(again.material(), material);
        let images: Vec<_> = again.images().collect();
        let expected = ImageUse {
            wrap: [Wrap::Clamp, Wrap::Mirror],
            filter: Filter::Pixelated,
        };
        assert_eq!(images[0], ("textures/a.png", expected));
        assert_eq!(images.len(), 2);
    }

    #[test]
    fn a_file_can_leave_things_out_but_not_make_them_up() {
        let file = MaterialFile::parse(br#"{"roughness": 0.2}"#).unwrap();
        assert_eq!(file.material().roughness, 0.2);
        assert_eq!(file.material().color, Vec3::ONE);
        assert!(MaterialFile::parse(br#"{"shine": 1}"#).is_err());
        assert!(MaterialFile::parse(br#"{"version": 9}"#).is_err());
    }

    #[test]
    fn a_png_keeps_every_pixel() {
        let pixels: Vec<u8> = (0..64).map(|it| it * 3).collect();
        let image = Image::new([4, 4], pixels).unwrap();
        let content = encode_image("a.png", &image).unwrap();
        assert_eq!(decode_image(&content).unwrap(), image);
        let content = encode_image("a.JPG", &image).unwrap();
        assert_eq!(decode_image(&content).unwrap().size(), [4, 4]);
    }
}
