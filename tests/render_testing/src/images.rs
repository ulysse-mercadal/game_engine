use std::path::Path;

/// Compares an image with a PNG. With `ENGINE_UPDATE_IMAGES`, it replaces the PNG
/// instead. Some differences are allowed, because graphics cards do not put the edges
/// of triangles at exactly the same place.
///
/// # Arguments
///
/// * `pixels` - The red, green, blue and alpha of each pixel.
/// * `size` - The width and the height, in pixels.
/// * `reference` - The path of the PNG.
///
/// # Panics
///
/// Panics if there is not the same number of pixels, or if too many of them are
/// different. In the second case, the image is saved in the temporary folder first.
/// Also panics if a file cannot be read or written.
pub fn compare(pixels: &[u8], size: [u32; 2], reference: &Path) {
    if std::env::var_os("ENGINE_UPDATE_IMAGES").is_some() {
        write_png(reference, size, pixels);
        return;
    }
    let expected = read_png(reference);
    assert_eq!(expected.len(), pixels.len(), "the size is different");
    let pairs = expected.chunks_exact(4).zip(pixels.chunks_exact(4));
    let different = pairs.filter(|(expected, actual)| {
        let mut channels = expected.iter().zip(*actual);
        channels.any(|(a, b)| a.abs_diff(*b) > 6)
    });
    let different = different.count();
    if different * 400 > pixels.len() {
        let name = reference.file_name().expect("the reference is a file");
        let actual = std::env::temp_dir().join(name);
        write_png(&actual, size, pixels);
        let (actual, reference) = (actual.display(), reference.display());
        panic!("{different} pixels are different in {actual} and {reference}");
    }
}

/// Saves an image.
///
/// # Arguments
///
/// * `path` - The path of the file.
/// * `size` - The width and the height, in pixels.
/// * `pixels` - The red, green, blue and alpha of each pixel.
fn write_png(path: &Path, size: [u32; 2], pixels: &[u8]) {
    let file = std::fs::File::create(path).expect("the image can be created");
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("the image is valid");
    writer.write_image_data(pixels).expect("the image is saved");
}

/// The pixels of an image.
///
/// # Arguments
///
/// * `path` - The path of the file.
fn read_png(path: &Path) -> Vec<u8> {
    let file = std::fs::File::open(path).expect("the reference exists");
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder.read_info().expect("the reference is a PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("it fits in memory")];
    reader
        .next_frame(&mut pixels)
        .expect("the reference is whole");
    pixels
}
