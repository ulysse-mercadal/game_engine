//! How the data of the scene reaches the passes.

use engine_api::Extensions;
use engine_api::ecs::{Definition, Resource, World};
use render::{Gpu, Problem, Renderer, ShaderFolder};
use render_api::wgpu::{Color, RenderPassDescriptor, TextureFormat};
use render_api::{
    CreateContext, ExtractContext, Extractor, Extractors, Format, NodeDesc, NodeKind, Output,
    OutputPort, PassContext, Pipeline, PrepareContext, RenderError, RenderNode, RenderNodes,
    ShaderSource, Size, TextureDesc, TextureWrite,
};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

const SIZE: [u32; 2] = [2, 2];

/// Brightness of the world, as the game sees it.
#[derive(Resource)]
#[resource(id = "test.sun")]
struct Sun(f64);

/// Same thing for passes.
#[derive(Resource)]
#[resource(id = "test.brightness")]
struct Brightness(f64);

mod rebuilt {
    use engine_api::ecs::Resource;

    /// Same type as `Brightness`, as a plugin built later would see it.
    #[derive(Resource)]
    #[resource(id = "test.brightness")]
    pub struct Brightness;
}

/// Sends the brightness of the sun, and counts as a scene with two large objects.
struct ExtractBrightness {
    provided: Definition,
    calls: Arc<AtomicU32>,
}

impl Extractor for ExtractBrightness {
    fn provides(&self) -> Definition {
        self.provided
    }

    fn extract(&self, context: &mut ExtractContext) -> Result<(), RenderError> {
        self.calls.fetch_add(1, Relaxed);
        context.sending.allows(1);
        context.sending.allows(1);
        let sun = context.world.resource::<Sun>();
        let sun = sun.ok_or_else(|| RenderError::new("there is no sun"))?;
        assert!(sun.0 >= 0.0, "a sun cannot be dark");
        context.inputs.insert(Brightness(sun.0));
        Ok(())
    }
}

/// What an extractor keeps for itself.
#[derive(Resource, Default)]
#[resource(id = "test.memory")]
struct Private(u32);

/// Does not send anything, but counts its calls in what it keeps.
struct ExtractWithMemory(Arc<AtomicU32>);

impl Extractor for ExtractWithMemory {
    fn provides(&self) -> Definition {
        Definition::resource::<Brightness>()
    }

    fn extract(&self, context: &mut ExtractContext) -> Result<(), RenderError> {
        let memory = context.inputs.get_or_default::<Private>();
        memory.0 += 1;
        self.0.store(memory.0, Relaxed);
        Ok(())
    }
}

/// Fills its output with the brightness.
struct Fill;

impl NodeKind for Fill {
    fn id(&self) -> &str {
        "fill"
    }

    fn create(&self, _: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        Ok(Box::new(Fill))
    }
}

impl RenderNode for Fill {
    fn describe(&self) -> NodeDesc {
        let color = TextureDesc {
            format: Format::Exact(TextureFormat::Rgba8Unorm),
            size: Size::Viewport { scale: 1.0 },
            write: TextureWrite::Attachment,
        };
        NodeDesc {
            outputs: vec![OutputPort {
                name: "color".into(),
                content: Output::Texture(color),
            }],
            scene: vec![Definition::resource::<Brightness>()],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, _: &PrepareContext) -> Result<(), RenderError> {
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let brightness = context.scene::<Brightness>().map_or(0.0, |it| it.0);
        let color = Color {
            r: brightness,
            ..Color::BLACK
        };
        let color = Some(context.cleared("color", color));
        context.encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[color],
            ..RenderPassDescriptor::default()
        });
    }
}

struct Studio {
    gpu: &'static Gpu,
    renderer: Renderer,
    world: World,
    calls: Arc<AtomicU32>,
}

/// A world with a node that needs a brightness, and something that provides it.
///
/// # Arguments
///
/// * `provided` - What the plugin says it provides, if there is one.
fn studio(provided: Option<Definition>) -> Studio {
    let calls = Arc::new(AtomicU32::new(0));
    let mut extensions = Extensions::default();
    extensions.provide::<RenderNodes>("fill", Box::new(Fill));
    if let Some(provided) = provided {
        let calls = calls.clone();
        let extractor = ExtractBrightness { provided, calls };
        extensions.provide::<Extractors>("sun", Box::new(extractor));
    }
    let mut world = World::default();
    world.insert_resource(extensions);
    world.insert_resource(Sun(1.0));
    let gpu = render_testing::any();
    Studio {
        renderer: Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone()),
        gpu,
        world,
        calls,
    }
}

impl Studio {
    /// Loads a pipeline, and returns the first problem.
    ///
    /// # Arguments
    ///
    /// * `pipeline` - The pipeline, as in a file.
    fn load(&mut self, pipeline: serde_json::Value) -> Result<(), Problem> {
        let pipeline = Pipeline::from_text(&pipeline.to_string()).expect("a valid file");
        let no_shader = ShaderFolder::new("nothing");
        let result = self.renderer.load(pipeline, &self.world, &no_shader, SIZE);
        result.map_err(|mut errors| errors.remove(0).problem)
    }

    fn render(&mut self) -> Result<u8, Problem> {
        let result = self.renderer.render(&self.world, SIZE);
        result.map_err(|mut errors| errors.remove(0).problem)?;
        let image = self.renderer.image().expect("an image was drawn");
        Ok(self.gpu.read(&image.texture).expect("the pixels are read")[0])
    }
}

fn fill() -> serde_json::Value {
    json!({ "version": 1, "nodes": { "a": { "kind": "fill" } }, "output": "a.color" })
}

#[test]
fn each_frame_shows_the_world_as_it_is() {
    let mut studio = studio(Some(Definition::resource::<Brightness>()));
    studio.load(fill()).unwrap();
    assert_eq!(studio.render().unwrap(), 255);
    studio.world.insert_resource(Sun(0.2));
    assert_eq!(studio.render().unwrap(), 51);
}

/// It is extracted once to check the pipeline, and once for the frame.
#[test]
fn only_what_active_passes_need_is_extracted_and_once() {
    let mut studio = studio(Some(Definition::resource::<Brightness>()));
    let pipeline = json!({
        "version": 1,
        "parameters": { "on": true },
        "nodes": {
            "a": { "kind": "fill" },
            "b": { "kind": "fill", "when": "on" },
            "unused": { "kind": "fill" }
        },
        "output": "a.color"
    });
    studio.load(pipeline).unwrap();
    studio.render().unwrap();
    assert_eq!(studio.calls.load(Relaxed), 2);
}

/// Another plugin may understand it in another way, even if its type is the same.
#[test]
fn an_extractor_finds_what_it_keeps_until_plugins_change() {
    let mut studio = studio(None);
    let calls = Arc::new(AtomicU32::new(0));
    let provide = |studio: &Studio, plugin| {
        let extensions = studio.world.resource_mut::<Extensions>();
        let mut extensions = extensions.expect("they were added");
        extensions.remove_plugin("before");
        extensions.provide::<Extractors>(plugin, Box::new(ExtractWithMemory(calls.clone())));
    };
    provide(&studio, "before");
    for expected in [2, 4] {
        studio.load(fill()).unwrap();
        studio.render().unwrap();
        assert_eq!(calls.load(Relaxed), expected);
    }
    provide(&studio, "after");
    for expected in [1, 2] {
        studio.load(fill()).unwrap();
        assert_eq!(calls.load(Relaxed), expected);
    }
}

#[test]
fn data_that_nobody_provides_is_an_error() {
    let mut studio = studio(None);
    let problem = studio.load(fill()).unwrap_err();
    assert_eq!(problem, Problem::MissingSceneData("test.brightness"));
}

#[test]
fn data_from_another_build_is_an_error() {
    let mut studio = studio(Some(Definition::resource::<rebuilt::Brightness>()));
    let problem = studio.load(fill()).unwrap_err();
    assert_eq!(problem, Problem::OutdatedSceneData("test.brightness"));
}

#[test]
fn an_extractor_that_fails_is_reported() {
    let mut studio = studio(Some(Definition::resource::<Brightness>()));
    studio.load(fill()).unwrap();
    studio.world.insert_resource(Sun(-1.0));
    let problem = studio.render().unwrap_err().to_string();
    assert!(problem.contains("panicked"), "{problem}");
    studio.world.remove_resource::<Sun>();
    let problem = studio.load(fill()).unwrap_err().to_string();
    assert!(problem.contains("there is no sun"), "{problem}");
}

#[test]
fn drawing_starts_again_once_the_world_is_fixed() {
    let mut studio = studio(Some(Definition::resource::<Brightness>()));
    studio.load(fill()).unwrap();
    studio.world.remove_resource::<Sun>();
    studio.render().unwrap_err();
    studio.world.insert_resource(Sun(1.0));
    assert_eq!(studio.render().unwrap(), 255);
}

#[test]
fn everything_is_sent_at_once_after_a_failure() {
    let mut studio = studio(Some(Definition::resource::<Brightness>()));
    studio.load(fill()).unwrap();
    studio.renderer.sending_limit = Some(1);
    studio.render().unwrap();
    assert!(studio.renderer.is_waiting());
    studio.world.remove_resource::<Sun>();
    assert!(studio.render().is_err() && !studio.renderer.is_waiting());
    studio.world.insert_resource(Sun(1.0));
    studio.render().unwrap();
    assert!(!studio.renderer.is_waiting());
    studio.render().unwrap();
    assert!(studio.renderer.is_waiting());
}

#[test]
fn two_plugins_cannot_provide_the_same_data() {
    let mut studio = studio(Some(Definition::resource::<Brightness>()));
    let copy = ExtractBrightness {
        provided: Definition::resource::<Brightness>(),
        calls: studio.calls.clone(),
    };
    let extensions = studio.world.resource_mut::<Extensions>();
    let mut extensions = extensions.expect("they were added");
    extensions.provide::<Extractors>("moon", Box::new(copy));
    drop(extensions);
    let expected = Problem::AmbiguousSceneData {
        data: "test.brightness",
        plugins: vec!["moon".into(), "sun".into()],
    };
    assert_eq!(studio.load(fill()).unwrap_err(), expected);
}

#[test]
fn a_shader_folder_only_gives_its_own_files() {
    let folder = ShaderFolder::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src"));
    assert!(folder.read("graph/mod.rs").is_ok());
    assert!(folder.read("./graph/./mod.rs").is_ok());
    for path in [
        "./../Cargo.toml",
        "../Cargo.toml",
        "/etc/hostname",
        "graph/../lib.rs",
        "nothing",
    ] {
        assert!(folder.read(path).is_err(), "{path}");
    }
}
