//! Draws a model in an image: `snapshot model.glb image.png`.

use render::Gpu;
use render_api::wgpu::Backends;
use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

const SIZE: [u32; 2] = [1280, 960];

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let [model, image] = &arguments[..] else {
        eprintln!("usage: snapshot <model> <image.png>");
        return ExitCode::FAILURE;
    };
    let model = Path::new(model);
    match run(model, Path::new(image)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: {error}", model.display());
            ExitCode::FAILURE
        }
    }
}

/// Draws a model, and saves the image. Tells the graphics card that is used, and the
/// warnings.
///
/// # Arguments
///
/// * `model` - The path of the model.
/// * `image` - The path of the image.
fn run(model: &Path, image: &Path) -> Result<(), Box<dyn Error>> {
    let gpu = Gpu::headless(Backends::PRIMARY).or_else(|_| Gpu::headless(Backends::GL))?;
    let info = gpu.info();
    println!("drawing with {} ({})", info.name, info.backend);
    let snapshot = snapshot::draw(&gpu, model, SIZE)?;
    for warning in &snapshot.warnings {
        println!("warning: {warning}");
    }
    snapshot::write_png(image, SIZE, &snapshot.pixels)
}
