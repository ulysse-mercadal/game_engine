//! What happens when the nodes of a plugin misbehave.

use engine_api::Extensions;
use render::{Gpu, Problem, Renderer};
use render_api::wgpu::{
    Backends, Color, Features, RenderPassDescriptor, ShaderModuleDescriptor, ShaderSource as Wgsl,
    TextureFormat,
};
use render_api::{
    CreateContext, Format, NodeDesc, NodeKind, Output, OutputPort, PassContext, Pipeline,
    PrepareContext, RenderError, RenderNode, RenderNodes, ShaderSource, Size, TextureDesc,
    TextureWrite,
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
    /// Draws with a depth buffer that does not exist.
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
            // Nothing can be drawn without a pipeline.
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

fn gpu() -> Gpu {
    Gpu::headless(Backends::all()).expect("a graphics API works on this machine")
}

fn new_renderer(gpu: &Gpu) -> Renderer {
    Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone())
}

fn extensions(fault: Fault, after: u32) -> (Extensions, Arc<AtomicU32>) {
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
    (extensions, recorded)
}

fn pipeline(node: serde_json::Value) -> Pipeline {
    let text = json!({ "version": 1, "nodes": { "a": node }, "output": "a.color" });
    Pipeline::from_text(&text.to_string()).expect("a valid file")
}

fn faulty() -> Pipeline {
    pipeline(json!({ "kind": "faulty" }))
}

fn first_pixel(gpu: &Gpu, renderer: &Renderer) -> [u8; 4] {
    let image = renderer.image().expect("an image was drawn");
    let pixels = gpu.read(&image.texture).expect("the pixels are read");
    pixels[..4].try_into().expect("four channels")
}

#[test]
fn faults_are_found_before_the_pipeline_is_used() {
    let gpu = gpu();
    let mut renderer = new_renderer(&gpu);
    let (good, _) = extensions(Fault::None, 0);
    let pipeline = pipeline(json!({ "kind": "good" }));
    renderer.load(pipeline, &good, &NoShader, SIZE).unwrap();
    renderer.render(SIZE).unwrap();
    for (fault, expected) in [
        (Fault::PanicInCreate, "panicked"),
        (Fault::PanicInPrepare, "prepare is broken"),
        (Fault::InvalidShader, "expected global item"),
        (Fault::PanicInRecord, "record is broken"),
        (Fault::InvalidCommands, "ipeline"),
    ] {
        let (extensions, _) = extensions(fault, 0);
        let errors = renderer.load(faulty(), &extensions, &NoShader, SIZE);
        let errors = errors.unwrap_err();
        assert_eq!(errors[0].node.as_deref(), Some("a"));
        let message = errors[0].to_string();
        assert!(message.contains(expected), "{message}");
        renderer.render(SIZE).unwrap();
        assert_eq!(first_pixel(&gpu, &renderer), [255; 4]);
    }
}

#[test]
fn a_node_that_fails_while_drawing_is_not_called_again() {
    let gpu = gpu();
    for fault in [Fault::PanicInRecord, Fault::InvalidCommands] {
        let mut renderer = new_renderer(&gpu);
        // Loading records once, then two frames are drawn.
        let (extensions, recorded) = extensions(fault, 3);
        renderer
            .load(faulty(), &extensions, &NoShader, SIZE)
            .unwrap();
        renderer.render(SIZE).unwrap();
        renderer.render(SIZE).unwrap();
        let errors = renderer.render(SIZE).unwrap_err();
        assert_eq!(renderer.render(SIZE).unwrap_err(), errors);
        assert_eq!(recorded.load(Relaxed), 4);
        assert_eq!(first_pixel(&gpu, &renderer), [255; 4]);
        // Another size is a reason to try again.
        assert!(renderer.render([2, 2]).is_err());
        assert_eq!(recorded.load(Relaxed), 5);
    }
}

#[test]
fn a_fallback_replaces_what_the_gpu_cannot_do() {
    let gpu = gpu();
    let mut renderer = new_renderer(&gpu);
    let (extensions, _) = extensions(Fault::Greedy, 0);
    let errors = renderer.load(faulty(), &extensions, &NoShader, SIZE);
    assert!(matches!(
        errors.unwrap_err()[0].problem,
        Problem::Unsupported(_)
    ));
    let fallback = json!({ "kind": "faulty", "fallbacks": [{ "kind": "good" }] });
    renderer
        .load(pipeline(fallback), &extensions, &NoShader, SIZE)
        .unwrap();
    renderer.render(SIZE).unwrap();
    let missing = json!({ "kind": "good", "fallbacks": [{ "kind": "nothing" }] });
    let errors = renderer.load(pipeline(missing), &extensions, &NoShader, SIZE);
    let expected = Problem::UnknownKind("nothing".into());
    assert_eq!(errors.unwrap_err()[0].problem, expected);
}

#[test]
fn a_kind_must_come_from_exactly_one_plugin() {
    let gpu = gpu();
    let mut renderer = new_renderer(&gpu);
    let (mut extensions, recorded) = extensions(Fault::None, 0);
    let mut problem = |extensions: &Extensions, kind: &str| {
        let pipeline = pipeline(json!({ "kind": kind }));
        let result = renderer.load(pipeline, extensions, &NoShader, SIZE);
        result.unwrap_err().remove(0).problem
    };
    let unknown = problem(&extensions, "nothing");
    assert_eq!(unknown, Problem::UnknownKind("nothing".into()));
    let copy = Kind {
        id: "good",
        fault: Fault::None,
        after: 0,
        recorded,
    };
    extensions.provide::<RenderNodes>("copy", Box::new(copy));
    let expected = Problem::AmbiguousKind {
        kind: "good".into(),
        plugins: vec!["copy".into(), "good".into()],
    };
    assert_eq!(problem(&extensions, "good"), expected);
}

#[test]
fn a_node_that_panics_when_dropped_does_no_harm() {
    let gpu = gpu();
    let mut renderer = new_renderer(&gpu);
    let (extensions, _) = extensions(Fault::PanicInDrop, 0);
    for _ in 0..2 {
        renderer
            .load(faulty(), &extensions, &NoShader, SIZE)
            .unwrap();
        renderer.render(SIZE).unwrap();
    }
}

#[test]
fn a_refused_variant_that_panics_when_dropped_does_no_harm() {
    let gpu = gpu();
    let mut renderer = new_renderer(&gpu);
    let (extensions, _) = extensions(Fault::GreedyAndPanicInDrop, 0);
    let errors = renderer.load(faulty(), &extensions, &NoShader, SIZE);
    assert!(errors.is_err());
}

#[test]
fn a_minimized_window_draws_nothing() {
    let gpu = gpu();
    let mut renderer = new_renderer(&gpu);
    let (extensions, recorded) = extensions(Fault::None, 0);
    renderer
        .load(faulty(), &extensions, &NoShader, SIZE)
        .unwrap();
    renderer.render([0, 4]).unwrap();
    assert!(renderer.image().is_none());
    assert_eq!(recorded.load(Relaxed), 1);
}
