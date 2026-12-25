//! Draws a model without a window, with the default pipeline of games.

use engine::Engine;
use engine_api::Assets;
use engine_api::ecs::World;
use glam::Vec3;
use import_types::{ImportReport, ImportReports, Model};
use light_types::DirectionalLight;
use render::{Gpu, Renderer, ShaderFolder};
use render_api::Pipeline;
use scene_types::{Camera, DrawnMeshes, GlobalTransform, Mesh, MeshInstance, Transform};
use std::error::Error;
use std::path::Path;

const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");

pub struct Snapshot {
    /// Red, green, blue and alpha, row by row from the top.
    pub pixels: Vec<u8>,
    /// What the file has that is not in the image.
    pub warnings: Vec<String>,
}

/// Draws a whole model, seen from the front and a bit from above.
///
/// # Arguments
///
/// * `gpu` - The graphics card.
/// * `model` - The path of the model.
/// * `size` - The width and the height of the image, in pixels.
///
/// # Errors
///
/// Fails if the model cannot be read, if it has nothing to draw, or if the image cannot
/// be drawn.
pub fn draw(gpu: &Gpu, model: &Path, size: [u32; 2]) -> Result<Snapshot, Box<dyn Error>> {
    scene::images::SENT.lock().unwrap().clear();
    let mut engine = start_engine()?;
    let warnings = import(&mut engine, model)?;
    add_light_and_camera(engine.world_mut(), size)?;
    update(&mut engine)?;
    let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
    let text = std::fs::read_to_string(Path::new(ASSETS).join("pipelines/forward.json"))?;
    let pipeline = Pipeline::from_text(&text)?;
    let shaders = ShaderFolder::new(ASSETS);
    let drawn = renderer.load(pipeline, engine.world(), &shaders, size);
    let drawn = drawn.and_then(|()| renderer.render(engine.world(), size));
    drawn.map_err(|errors| join(&errors))?;
    let image = renderer.image().ok_or("the image is empty")?;
    let pixels = gpu.read(&image.texture)?;
    let show = |name: &str, pixels: &[u8]| {
        let mut colors = std::collections::BTreeMap::new();
        for color in pixels.chunks_exact(4) {
            *colors.entry(color.to_vec()).or_insert(0) += 1;
        }
        let kinds = colors.len();
        let mut colors: Vec<_> = colors.into_iter().collect();
        colors.sort_by_key(|it| std::cmp::Reverse(it.1));
        colors.truncate(4);
        eprintln!("WRONG {name}: {kinds} colors, {colors:?}");
    };
    eprintln!("WRONG {:?} {:?}", gpu.info().backend, renderer.stats());
    show("first", &pixels);
    let sent = std::mem::take(&mut *scene::images::SENT.lock().unwrap());
    for texture in &sent {
        use render_api::wgpu::*;
        for level in 0..texture.mip_level_count() {
            let size = texture.size().mip_level_size(level, TextureDimension::D2);
            let copy = gpu.device.create_texture(&TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: texture.format(),
                usage: TextureUsages::COPY_SRC | TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let mut from = texture.as_image_copy();
            from.mip_level = level;
            let mut encoder = gpu.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_texture(from, copy.as_image_copy(), size);
            gpu.queue.submit([encoder.finish()]);
            show(&format!("image {:?} level {level}", texture.size()), &gpu.read(&copy)?);
        }
    }
    show("again", &gpu.read(&image.texture)?);
    let drawn = renderer.render(engine.world(), size);
    drawn.map_err(|errors| join(&errors))?;
    show("next", &gpu.read(&renderer.image().ok_or("empty")?.texture)?);
    let drawn = renderer.render(engine.world(), [size[0], size[1] + 1]);
    drawn.map_err(|errors| join(&errors))?;
    show("other size", &gpu.read(&renderer.image().ok_or("empty")?.texture)?);
    let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
    let pipeline = Pipeline::from_text(&text)?;
    let drawn = renderer.load(pipeline, engine.world(), &shaders, size);
    let drawn = drawn.and_then(|()| renderer.render(engine.world(), size));
    drawn.map_err(|errors| join(&errors))?;
    show("new renderer", &gpu.read(&renderer.image().ok_or("empty")?.texture)?);
    let places = engine.world().query::<(&Camera, &GlobalTransform)>();
    places.iter().for_each(|it| eprintln!("WRONG {it:?}"));
    let places = engine.world().query::<(&MeshInstance, &GlobalTransform)>();
    places.iter().for_each(|it| eprintln!("WRONG {it:?}"));
    Ok(Snapshot { pixels, warnings })
}

fn start_engine() -> Result<Engine, Box<dyn Error>> {
    let plugins = [
        &shader_pass::ENGINE_PLUGIN,
        &scene::ENGINE_PLUGIN,
        &light::ENGINE_PLUGIN,
        &shadow::ENGINE_PLUGIN,
        &forward::ENGINE_PLUGIN,
        &import::ENGINE_PLUGIN,
        &gltf_import::ENGINE_PLUGIN,
    ];
    let mut engine = Engine::default();
    engine.share(render::definitions());
    engine.install(plugins.map(|plugin| (plugin.create)()).into())?;
    Ok(engine)
}

/// Reads a model, and returns the warnings.
///
/// # Arguments
///
/// * `engine` - The engine that gets it.
/// * `path` - The path of the model.
fn import(engine: &mut Engine, path: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let name = path.file_name().ok_or("this is not a file")?;
    let name = name.to_string_lossy().into_owned();
    let folder = path.parent().unwrap_or(Path::new("")).to_owned();
    let world = engine.world_mut();
    let assets = world.resource_mut::<Assets>();
    assets.ok_or("the engine has no assets")?.folder = folder;
    world.spawn(Model { path: name.clone() })?;
    update(engine)?;
    let reports = engine.world().resource::<ImportReports>();
    let report = reports.and_then(|reports| reports.0.get(&name).cloned());
    match report.ok_or("the file was not read")? {
        ImportReport::Imported(warnings) => Ok(warnings),
        ImportReport::Failed(error) => Err(error.into()),
        ImportReport::Reading => Err("the file is still being read".into()),
    }
}

/// Runs the engine until everything is there.
///
/// # Arguments
///
/// * `engine` - The engine.
fn update(engine: &mut Engine) -> Result<(), String> {
    let failures = engine.settle();
    let messages: Vec<_> = failures.iter().map(|it| format!("{it:?}")).collect();
    match messages.is_empty() {
        true => Ok(()),
        false => Err(messages.join("\n")),
    }
}

/// Adds the sun, and a camera that sees the whole model.
///
/// # Arguments
///
/// * `world` - The world that has the model.
/// * `size` - The width and the height of the image, in pixels.
fn add_light_and_camera(world: &mut World, size: [u32; 2]) -> Result<(), Box<dyn Error>> {
    let (center, radius) = bounds(world).ok_or("the model has nothing to draw")?;
    let ratio = size[0] as f32 / size[1] as f32;
    let from = Vec3::new(0.4, 0.3, 1.0);
    world.spawn(Camera::around(center, radius, from, ratio))?;
    let sun = Transform::default().looking_at(Vec3::new(-0.4, -0.7, -0.8));
    world.spawn((DirectionalLight::default(), sun))?;
    Ok(())
}

/// Center and radius of a sphere around everything there is to draw. `None` if there is
/// nothing.
///
/// # Arguments
///
/// * `world` - The world.
fn bounds(world: &World) -> Option<(Vec3, f32)> {
    let assets = world.resource::<Assets>()?;
    let instances = world.query::<(&MeshInstance, &GlobalTransform)>();
    let computed = world.query::<(&DrawnMeshes, &GlobalTransform)>();
    let computed = computed
        .iter()
        .flat_map(|(meshes, place)| meshes.0.iter().map(move |mesh| (mesh, place)));
    let points = instances
        .iter()
        .chain(computed)
        .flat_map(|(object, place)| {
            let mesh = assets.get::<Mesh>(&object.mesh);
            let vertices = mesh.map_or(&[][..], Mesh::vertices);
            let positions = vertices.iter().map(|vertex| Vec3::from(vertex.position));
            positions.map(|position| place.affine.transform_point3(position))
        });
    let corners = points.map(|point| (point, point));
    let (low, high) =
        corners.reduce(|(low, high), (point, _)| (low.min(point), high.max(point)))?;
    let radius = low.distance(high) / 2.0;
    (radius > 0.0).then(|| (low.midpoint(high), radius))
}

/// All the errors as one text.
///
/// # Arguments
///
/// * `errors` - The errors.
fn join(errors: &[render::GraphError]) -> String {
    let messages: Vec<_> = errors.iter().map(ToString::to_string).collect();
    messages.join("\n")
}

/// Saves an image.
///
/// # Arguments
///
/// * `path` - The path of the file.
/// * `size` - The width and the height, in pixels.
/// * `pixels` - The red, green, blue and alpha of each pixel.
///
/// # Errors
///
/// Fails if the file cannot be written, or if there is not the right number of pixels.
pub fn write_png(path: &Path, size: [u32; 2], pixels: &[u8]) -> Result<(), Box<dyn Error>> {
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header()?.write_image_data(pixels)?;
    Ok(())
}
