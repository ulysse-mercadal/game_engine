//! What happens when the nodes of a plugin misbehave.

use engine_api::Extensions;
use engine_api::ecs::World;
use render::{Gpu, Problem, Renderer};
use render_api::wgpu::{
    Color, Features, RenderPassDescriptor, ShaderModuleDescriptor, ShaderSource as Wgsl,
    TextureFormat,
};
use render_api::{
    CreateContext, Format, FrameStats, InputKind, InputPort, NodeDesc, NodeKind, Output,
    OutputPort, PassContext, Pipeline, PrepareContext, RenderError, RenderNode, RenderNodes,
    ShaderSource, Size, TextureDesc, TextureKind, TextureWrite, Value,
};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

const SIZE: [u32; 2] = [4, 4];

/// What a test node does wrong.
#[derive(Clone, Copy, PartialEq)]
enum Fault {
    None,
    PanicInCreate,
    PanicInPrepare,
    InvalidShader,
    PanicInRecord,
    /// Draws without a pipeline, which is not possible.
    InvalidCommands,
    /// Asks for something that no card has here.
    Greedy,
    PanicInDrop,
    /// Both of them.
    GreedyAndPanicInDrop,
}

struct Kind {
    id: &'static str,
    fault: Fault,
    /// The fault only happens once this many frames were recorded.
    after: u32,
    recorded: Arc<AtomicU32>,
}

struct Node {
    fault: Fault,
    after: u32,
    recorded: Arc<AtomicU32>,
}

impl NodeKind for Kind {
    fn id(&self) -> &str {
        self.id
    }

    fn create(&self, _: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        assert!(self.fault != Fault::PanicInCreate, "create is broken");
        Ok(Box::new(Node {
            fault: self.fault,
            after: self.after,
            recorded: self.recorded.clone(),
        }))
    }
}

impl RenderNode for Node {
    fn describe(&self) -> NodeDesc {
        let color = TextureDesc {
            format: Format::Exact(TextureFormat::Rgba8Unorm),
            size: Size::Viewport { scale: 1.0 },
            write: TextureWrite::Attachment,
        };
        NodeDesc {
            inputs: vec![InputPort {
                name: "source".into(),
                kind: InputKind::Texture(TextureKind::Float),
                optional: true,
            }],
            outputs: vec![OutputPort {
                name: "color".into(),
                content: Output::Texture(color),
            }],
            features: match self.fault {
                Fault::Greedy | Fault::GreedyAndPanicInDrop => Features::EXPERIMENTAL_RAY_QUERY,
                _ => Features::empty(),
            },
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        assert!(self.fault != Fault::PanicInPrepare, "prepare is broken");
        if self.fault == Fault::InvalidShader {
            let _ = context.device.create_shader_module(ShaderModuleDescriptor {
                label: None,
                source: Wgsl::Wgsl("not a shader".into()),
            });
        }
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let is_late = self.recorded.fetch_add(1, Relaxed) >= self.after;
        assert!(
            self.fault != Fault::PanicInRecord || !is_late,
            "record is broken"
        );
        let color = Some(context.cleared("color", Color::WHITE));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[color],
            ..RenderPassDescriptor::default()
        });
        if self.fault == Fault::InvalidCommands && is_late {
            pass.draw(0..3, 0..1);
        }
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        let is_broken = matches!(self.fault, Fault::PanicInDrop | Fault::GreedyAndPanicInDrop);
        assert!(!is_broken, "drop is broken");
    }
}

struct NoShader;

impl ShaderSource for NoShader {
    fn read(&self, path: &str) -> Result<String, RenderError> {
        Err(RenderError::new(format!("{path} does not exist")))
    }
}

/// A renderer without a pipeline.
///
/// # Arguments
///
/// * `gpu` - The card.
fn new_renderer(gpu: &Gpu) -> Renderer {
    Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone())
}

/// A world with a node that works and one that does not, and how many times they
/// recorded.
///
/// # Arguments
///
/// * `fault` - What goes wrong with the second one.
/// * `after` - How many times it works before.
fn new_world(fault: Fault, after: u32) -> (World, Arc<AtomicU32>) {
    let mut extensions = Extensions::default();
    let recorded = Arc::new(AtomicU32::new(0));
    let kind = |id, fault| Kind {
        id,
        fault,
        after,
        recorded: recorded.clone(),
    };
    extensions.provide::<RenderNodes>("good", Box::new(kind("good", Fault::None)));
    extensions.provide::<RenderNodes>("faulty", Box::new(kind("faulty", fault)));
    let mut world = World::default();
    world.insert_resource(extensions);
    (world, recorded)
}

/// A pipeline with a single node.
///
/// # Arguments
///
/// * `node` - The node, as in a pipeline file.
fn pipeline(node: serde_json::Value) -> Pipeline {
    let text = json!({ "version": 1, "nodes": { "a": node }, "output": "a.color" });
    Pipeline::from_text(&text.to_string()).expect("a valid file")
}

fn faulty() -> Pipeline {
    pipeline(json!({ "kind": "faulty" }))
}

/// The first pixel of the last image.
///
/// # Arguments
///
/// * `gpu` - The card.
/// * `renderer` - What drew it.
fn first_pixel(gpu: &Gpu, renderer: &Renderer) -> [u8; 4] {
    let image = renderer.image().expect("an image was drawn");
    let pixels = gpu.read(&image.texture).expect("the pixels are read");
    pixels[..4].try_into().expect("four channels")
}

#[test]
fn faults_are_found_before_the_pipeline_is_used() {
    let gpu = render_testing::any();
    let mut renderer = new_renderer(gpu);
    let (good, _) = new_world(Fault::None, 0);
    let pipeline = pipeline(json!({ "kind": "good" }));
    renderer.load(pipeline, &good, &NoShader, SIZE).unwrap();
    renderer.render(&good, SIZE).unwrap();
    for (fault, expected) in [
        (Fault::PanicInCreate, "panicked"),
        (Fault::PanicInPrepare, "prepare is broken"),
        (Fault::InvalidShader, "expected global item"),
        (Fault::PanicInRecord, "record is broken"),
        (Fault::InvalidCommands, "ipeline"),
    ] {
        let (world, _) = new_world(fault, 0);
        let errors = renderer.load(faulty(), &world, &NoShader, SIZE);
        let errors = errors.unwrap_err();
        assert_eq!(errors[0].node.as_deref(), Some("a"));
        let message = errors[0].to_string();
        assert!(message.contains(expected), "{message}");
        renderer.render(&good, SIZE).unwrap();
        assert_eq!(first_pixel(gpu, &renderer), [255; 4]);
    }
}

/// Loading records once, then two frames are drawn. Another size is a reason to try
/// again.
#[test]
fn a_node_that_fails_while_drawing_is_not_called_again() {
    let gpu = render_testing::any();
    for fault in [Fault::PanicInRecord, Fault::InvalidCommands] {
        let mut renderer = new_renderer(gpu);
        let (world, recorded) = new_world(fault, 3);
        renderer.load(faulty(), &world, &NoShader, SIZE).unwrap();
        renderer.render(&world, SIZE).unwrap();
        renderer.render(&world, SIZE).unwrap();
        let errors = renderer.render(&world, SIZE).unwrap_err();
        assert_eq!(renderer.render(&world, SIZE).unwrap_err(), errors);
        assert_eq!(recorded.load(Relaxed), 4);
        assert_eq!(first_pixel(gpu, &renderer), [255; 4]);
        assert!(renderer.render(&world, [2, 2]).is_err());
        assert_eq!(recorded.load(Relaxed), 5);
    }
}

/// The switch was turned while the node still worked.
#[test]
fn a_switch_goes_back_if_its_node_cannot_draw_anymore() {
    let gpu = render_testing::any();
    let text = json!({
        "version": 1,
        "parameters": { "effect": false },
        "nodes": {
            "effect": { "kind": "faulty", "when": "effect" },
            "end": { "kind": "good", "inputs": { "source": "effect.color" } }
        },
        "output": "end.color"
    });
    let pipeline = Pipeline::from_text(&text.to_string()).expect("a valid file");
    for fault in [
        Fault::PanicInPrepare,
        Fault::PanicInRecord,
        Fault::InvalidCommands,
    ] {
        let mut renderer = new_renderer(gpu);
        let (good, _) = new_world(Fault::None, 0);
        let load = |renderer: &mut Renderer, world: &World| {
            renderer.load(pipeline.clone(), world, &NoShader, SIZE)
        };
        load(&mut renderer, &good).unwrap();
        let on = [("effect", Value::Bool(true))];
        renderer.set_parameters(&good, on).unwrap();
        let (broken, _) = new_world(fault, 0);
        load(&mut renderer, &broken).unwrap();
        renderer.render(&broken, SIZE).unwrap();
        assert_eq!(first_pixel(gpu, &renderer), [255; 4]);
        load(&mut renderer, &good).unwrap();
        renderer.render(&good, SIZE).unwrap();
        assert_eq!(renderer.stats().passes.len(), 2, "the switch is on again");
    }
}

#[test]
fn a_fallback_replaces_what_the_gpu_cannot_do() {
    let gpu = render_testing::any();
    let mut renderer = new_renderer(gpu);
    let (world, _) = new_world(Fault::Greedy, 0);
    let errors = renderer.load(faulty(), &world, &NoShader, SIZE);
    assert!(matches!(
        errors.unwrap_err()[0].problem,
        Problem::Unsupported(_)
    ));
    let fallback = json!({ "kind": "faulty", "fallbacks": [{ "kind": "good" }] });
    renderer
        .load(pipeline(fallback), &world, &NoShader, SIZE)
        .unwrap();
    renderer.render(&world, SIZE).unwrap();
    let missing = json!({ "kind": "good", "fallbacks": [{ "kind": "nothing" }] });
    let errors = renderer.load(pipeline(missing), &world, &NoShader, SIZE);
    let expected = Problem::UnknownKind("nothing".into());
    assert_eq!(errors.unwrap_err()[0].problem, expected);
}

#[test]
fn a_kind_must_come_from_exactly_one_plugin() {
    let gpu = render_testing::any();
    let mut renderer = new_renderer(gpu);
    let (world, recorded) = new_world(Fault::None, 0);
    let mut problem = |kind: &str| {
        let pipeline = pipeline(json!({ "kind": kind }));
        let result = renderer.load(pipeline, &world, &NoShader, SIZE);
        result.unwrap_err().remove(0).problem
    };
    let unknown = problem("nothing");
    assert_eq!(unknown, Problem::UnknownKind("nothing".into()));
    let copy = Kind {
        id: "good",
        fault: Fault::None,
        after: 0,
        recorded,
    };
    let extensions = world.resource_mut::<Extensions>();
    let mut extensions = extensions.expect("they were added");
    extensions.provide::<RenderNodes>("copy", Box::new(copy));
    drop(extensions);
    let expected = Problem::AmbiguousKind {
        kind: "good".into(),
        plugins: vec!["copy".into(), "good".into()],
    };
    assert_eq!(problem("good"), expected);
}

#[test]
fn a_node_that_panics_when_dropped_does_no_harm() {
    let gpu = render_testing::any();
    let mut renderer = new_renderer(gpu);
    let (world, _) = new_world(Fault::PanicInDrop, 0);
    for _ in 0..2 {
        renderer.load(faulty(), &world, &NoShader, SIZE).unwrap();
        renderer.render(&world, SIZE).unwrap();
    }
}

#[test]
fn a_refused_variant_that_panics_when_dropped_does_no_harm() {
    let gpu = render_testing::any();
    let mut renderer = new_renderer(gpu);
    let (world, _) = new_world(Fault::GreedyAndPanicInDrop, 0);
    let errors = renderer.load(faulty(), &world, &NoShader, SIZE);
    assert!(errors.is_err());
}

#[test]
fn a_minimized_window_draws_nothing() {
    let gpu = render_testing::any();
    let mut renderer = new_renderer(gpu);
    let (world, recorded) = new_world(Fault::None, 0);
    renderer.load(faulty(), &world, &NoShader, SIZE).unwrap();
    renderer.render(&world, [0, 4]).unwrap();
    assert!(renderer.image().is_none());
    assert_eq!(recorded.load(Relaxed), 1);
}

/// The node is recorded once more than it is drawn, to check the pipeline.
#[test]
fn a_frame_that_fails_has_no_statistics() {
    let gpu = render_testing::any();
    let mut renderer = new_renderer(gpu);
    renderer.measure_time();
    let (world, _) = new_world(Fault::PanicInRecord, 2);
    renderer.load(faulty(), &world, &NoShader, SIZE).unwrap();
    renderer.render(&world, SIZE).unwrap();
    assert_eq!(renderer.stats().passes[0].node, "a");
    renderer.render(&world, SIZE).unwrap_err();
    assert_eq!(*renderer.stats(), FrameStats::default());
}
