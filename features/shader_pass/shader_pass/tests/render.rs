//! Draws small images with every graphics API of the machine and checks the pixels.

use engine::Engine;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest};
use render::{Gpu, GraphError, Renderer};
use render_api::wgpu::{Backend, DeviceDescriptor, RenderPassDescriptor, TextureFormat};
use render_api::{
    CreateContext, Format, NodeDesc, NodeKind, Output, OutputPort, PassContext, Pipeline,
    PrepareContext, RenderError, RenderNode, RenderNodes, ShaderSource, Size, TextureDesc,
    TextureWrite, Value,
};
use serde_json::json;
use std::collections::HashMap;

const SIZE: [u32; 2] = [8, 4];

/// Shaders by path.
struct Shaders(HashMap<&'static str, &'static str>);

impl ShaderSource for Shaders {
    fn read(&self, path: &str) -> Result<String, RenderError> {
        let source = self.0.get(path);
        let source = source.ok_or_else(|| RenderError::new(format!("{path} does not exist")))?;
        Ok((*source).to_owned())
    }
}

struct Studio {
    gpu: Gpu,
    engine: Engine,
    shaders: Shaders,
    renderer: Renderer,
}

impl Studio {
    /// Loads a pipeline, for the size of the tests.
    ///
    /// # Arguments
    ///
    /// * `pipeline` - The pipeline.
    fn load(&mut self, pipeline: serde_json::Value) -> Result<(), Vec<GraphError>> {
        let pipeline = Pipeline::from_text(&pipeline.to_string()).expect("a valid file");
        let world = self.engine.world();
        self.renderer.load(pipeline, world, &self.shaders, SIZE)
    }

    /// Changes a parameter of the pipeline.
    ///
    /// # Arguments
    ///
    /// * `parameter` - Name of the parameter.
    /// * `value` - Its new value.
    fn set(&mut self, parameter: &str, value: Value) -> Result<(), Vec<GraphError>> {
        let world = self.engine.world();
        self.renderer.set_parameters(world, [(parameter, value)])
    }

    fn render(&mut self) {
        self.render_at(SIZE).expect("the frame is drawn");
    }

    /// Draws an image.
    ///
    /// # Arguments
    ///
    /// * `size` - Width and height of the image.
    fn render_at(&mut self, size: [u32; 2]) -> Result<(), Vec<GraphError>> {
        self.renderer.render(self.engine.world(), size)
    }

    /// Color of a pixel of the last image, for an image of 8 bits per channel.
    ///
    /// # Arguments
    ///
    /// * `x` - Column, from the left.
    /// * `y` - Row, from the top.
    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let texture = &self.renderer.image().expect("an image was drawn").texture;
        let pixels = self.gpu.read(texture).expect("the pixels are read");
        let start = ((y * texture.width() + x) * 4) as usize;
        pixels[start..start + 4].try_into().expect("four channels")
    }
}

/// Plugin that writes a depth of 0.4, along with a stencil.
struct DepthPlugin;

struct DepthNode;

impl LogicPlugin for DepthPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.depth", "1.0.0")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<RenderNodes>(Box::new(DepthNode));
    }
}

impl NodeKind for DepthNode {
    fn id(&self) -> &str {
        "test.depth"
    }

    fn create(&self, _: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        Ok(Box::new(DepthNode))
    }
}

impl RenderNode for DepthNode {
    fn describe(&self) -> NodeDesc {
        let depth = Output::Texture(TextureDesc {
            format: Format::Exact(TextureFormat::Depth24PlusStencil8),
            size: Size::Viewport { scale: 1.0 },
            write: TextureWrite::Attachment,
        });
        NodeDesc {
            outputs: vec![OutputPort {
                name: "depth".into(),
                content: depth,
            }],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, _: &PrepareContext) -> Result<(), RenderError> {
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let depth = context.depth("depth", Some(0.4));
        context.encoder.begin_render_pass(&RenderPassDescriptor {
            depth_stencil_attachment: Some(depth),
            ..RenderPassDescriptor::default()
        });
    }
}

/// Runs a test with each API of this machine.
///
/// # Arguments
///
/// * `shaders` - Path and text of the shaders.
/// * `test` - The test.
fn with_every_api(shaders: &[(&'static str, &'static str)], test: impl Fn(&mut Studio)) {
    for gpu in render_testing::all() {
        let mut engine = Engine::default();
        let plugin = (shader_pass::ENGINE_PLUGIN.create)();
        let plugins = vec![plugin, Box::new(DepthPlugin)];
        engine.install(plugins).expect("the plugins start");
        test(&mut Studio {
            gpu: gpu.clone(),
            engine,
            shaders: Shaders(shaders.iter().copied().collect()),
            renderer: Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone()),
        });
    }
}

/// Checks a color, with a difference of at most 1 in each channel.
///
/// # Arguments
///
/// * `actual` - The color that was drawn.
/// * `expected` - The color that it must have.
fn assert_close(actual: [u8; 4], expected: [u8; 4]) {
    let close = actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1);
    assert!(close, "{actual:?} instead of {expected:?}");
}

/// Node that writes 8 bits per channel.
///
/// # Arguments
///
/// * `path` - Path of the shader.
/// * `inputs` - What its inputs are linked to.
fn shader(path: &str, inputs: serde_json::Value) -> serde_json::Value {
    json!({
        "kind": "shader.fullscreen",
        "settings": { "shader": path, "outputs": { "color": { "format": "rgba8unorm" } } },
        "inputs": inputs
    })
}

const GRADIENT: &str = "
    @fragment fn main(@location(0) uv: vec2f) -> @location(0) vec4f {
        return vec4f(uv, 0.0, 1.0);
    }";

const INVERT: &str = "
    @group(0) @binding(0) var source: texture_2d<f32>;
    @group(0) @binding(1) var pixels: sampler;

    @fragment fn main(@location(0) uv: vec2f) -> @location(0) vec4f {
        return vec4f(1.0 - textureSample(source, pixels, uv).rgb, 1.0);
    }";

/// Pixels are sampled at their center: the first one is at 1/16 and 1/8.
#[test]
fn a_shader_reads_the_result_of_another() {
    with_every_api(&[("gradient", GRADIENT), ("invert", INVERT)], |studio| {
        let nodes = json!({
            "gradient": shader("gradient", json!({})),
            "invert": shader("invert", json!({ "source": "gradient.color" })),
        });
        studio
            .load(json!({ "version": 1, "nodes": nodes, "output": "invert.color" }))
            .unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [239, 223, 255, 255]);
        assert_close(studio.pixel(7, 3), [16, 32, 255, 255]);
    });
}

const ACCUMULATE: &str = "
    @group(0) @binding(0) var history: texture_2d<f32>;

    @fragment fn main(@builtin(position) position: vec4f) -> @location(0) vec4f {
        return textureLoad(history, vec2i(position.xy), 0) + vec4f(0.2);
    }";

/// The image stays when the same pipeline is loaded again, as after a change of shader.
/// With another size, there is nothing to continue from.
#[test]
fn a_shader_reads_its_previous_image() {
    with_every_api(&[("accumulate", ACCUMULATE)], |studio| {
        let history = json!({ "history": "trail.color@previous" });
        let pipeline = json!({
            "version": 1,
            "nodes": { "trail": shader("accumulate", history) },
            "output": "trail.color"
        });
        studio.load(pipeline.clone()).unwrap();
        for expected in [51, 102, 153] {
            studio.render();
            assert_close(studio.pixel(3, 2), [expected; 4]);
        }
        studio.load(pipeline).unwrap();
        studio.render();
        assert_close(studio.pixel(3, 2), [204; 4]);
        studio.render_at([16, 16]).unwrap();
        assert_close(studio.pixel(12, 12), [51; 4]);
    });
}

const FADE: &str = "
    struct Values { first_frame: u32 }
    @group(0) @binding(0) var history: texture_2d<f32>;
    @group(0) @binding(1) var<uniform> values: Values;

    @fragment fn main() -> @location(0) vec4f {
        let previous = textureLoad(history, vec2i(0), 0);
        return select(previous - 0.2, vec4f(1.0), values.first_frame == 1u);
    }";

#[test]
fn a_shader_knows_when_there_is_no_previous_image() {
    with_every_api(&[("fade", FADE)], |studio| {
        let node = shader("fade", json!({ "history": "fade.color@previous" }));
        let nodes = json!({ "fade": node });
        studio
            .load(json!({ "version": 1, "nodes": nodes, "output": "fade.color" }))
            .unwrap();
        for expected in [255, 204, 153] {
            studio.render();
            assert_close(studio.pixel(0, 0), [expected; 4]);
        }
        studio.render_at([2, 2]).unwrap();
        assert_close(studio.pixel(0, 0), [255; 4]);
    });
}

const SHOW_DEPTH: &str = "
    @group(0) @binding(0) var depth: texture_2d<f32>;

    @fragment fn main(@builtin(position) position: vec4f) -> @location(0) vec4f {
        return vec4f(textureLoad(depth, vec2i(position.xy), 0).r);
    }";

#[test]
fn the_depth_of_a_texture_with_a_stencil_can_be_read() {
    with_every_api(&[("show", SHOW_DEPTH)], |studio| {
        let nodes = json!({
            "scene": { "kind": "test.depth" },
            "show": shader("show", json!({ "depth": "scene.depth" })),
        });
        studio
            .load(json!({ "version": 1, "nodes": nodes, "output": "show.color" }))
            .unwrap();
        studio.render();
        assert_close(studio.pixel(1, 1), [102; 4]);
    });
}

const COPY: &str = "
    @group(0) @binding(0) var color: texture_2d<f32>;

    @fragment fn main(@builtin(position) position: vec4f) -> @location(0) vec4f {
        return textureLoad(color, vec2i(position.xy), 0);
    }";

#[test]
fn an_input_and_an_output_can_have_the_same_name() {
    with_every_api(&[("gradient", GRADIENT), ("copy", COPY)], |studio| {
        let mut copy = shader("copy", json!({ "color": "gradient.color" }));
        copy["settings"] = json!({ "shader": "copy" });
        let nodes = json!({
            "gradient": shader("gradient", json!({})),
            "copy": copy,
            "show": shader("copy", json!({ "color": "copy.color" })),
        });
        studio
            .load(json!({ "version": 1, "nodes": nodes, "output": "show.color" }))
            .unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [16, 32, 0, 255]);
    });
}

const HALF: &str = "
    enable f16;

    @fragment fn main() -> @location(0) vec4f {
        return vec4f(vec4<f16>(1.0h));
    }";

/// OpenGL is left out: a second device would break the first one, because they share a
/// context.
#[test]
fn a_fallback_replaces_a_shader_the_gpu_cannot_run() {
    with_every_api(&[("gradient", GRADIENT), ("half", HALF)], |studio| {
        if studio.gpu.info().backend == Backend::Gl {
            return;
        }
        let descriptor = DeviceDescriptor {
            required_limits: studio.gpu.adapter.limits(),
            ..DeviceDescriptor::default()
        };
        let device = pollster::block_on(studio.gpu.adapter.request_device(&descriptor));
        (studio.gpu.device, studio.gpu.queue) = device.expect("a device without any feature");
        let Gpu {
            adapter,
            device,
            queue,
            ..
        } = studio.gpu.clone();
        studio.renderer = Renderer::new(&adapter, device, queue);
        let fallback = shader("gradient", json!({}))["settings"].clone();
        let unusual_format = json!({
            "shader": "gradient",
            "outputs": { "color": { "format": "rgba16unorm" } }
        });
        for settings in [json!({ "shader": "half" }), unusual_format] {
            let mut node = json!({ "kind": "shader.fullscreen", "settings": settings });
            let load = |studio: &mut Studio, node: &serde_json::Value| {
                let nodes = json!({ "a": node });
                studio.load(json!({ "version": 1, "nodes": nodes, "output": "a.color" }))
            };
            assert!(load(studio, &node).is_err());
            node["fallbacks"] = json!([{ "kind": "shader.fullscreen", "settings": fallback }]);
            load(studio, &node).unwrap();
            studio.render();
            assert_close(studio.pixel(0, 0), [16, 32, 0, 255]);
        }
    });
}

const SHRINK: &str = "
    struct Values { iteration: u32 }
    @group(0) @binding(0) var source: texture_2d<f32>;
    @group(0) @binding(1) var<uniform> values: Values;

    @fragment fn main(@builtin(position) position: vec4f) -> @location(0) vec4f {
        let color = textureLoad(source, vec2i(position.xy) * 2, 0);
        return vec4f(color.r, f32(values.iteration) / 5.0, color.g, 1.0);
    }";

/// Red comes from the first pixel, green and blue tell the iterations.
#[test]
fn a_repeated_shader_knows_its_iteration_and_can_shrink() {
    with_every_api(&[("gradient", GRADIENT), ("shrink", SHRINK)], |studio| {
        let shrink = json!({
            "kind": "shader.fullscreen",
            "settings": {
                "shader": "shrink",
                "outputs": { "color": { "like": "source", "scale": 0.5 } }
            },
            "inputs": { "source": "gradient.color" },
            "repeat": { "times": 2, "output": "color", "input": "source" }
        });
        let nodes = json!({ "gradient": shader("gradient", json!({})), "shrink": shrink });
        studio
            .load(json!({ "version": 1, "nodes": nodes, "output": "shrink.color" }))
            .unwrap();
        studio.render();
        let texture = &studio.renderer.image().unwrap().texture;
        assert_eq!([texture.width(), texture.height()], [2, 1]);
        assert_close(studio.pixel(0, 0), [16, 51, 0, 255]);
    });
}

const TINT: &str = "
    struct Values { strength: f32, tint: vec3f, steps: u32 }
    @group(0) @binding(0) var<uniform> values: Values;

    struct Result {
        @location(1) tinted: vec4f,
        @location(0) steps: u32,
    }

    @fragment fn main() -> Result {
        return Result(vec4f(values.tint * values.strength, 1.0), values.steps);
    }";

const COUNT: &str = "
    @group(0) @binding(3) var steps: texture_2d<u32>;
    @group(0) @binding(5) var tinted: texture_2d<f32>;

    @fragment fn main() -> @location(0) vec4f {
        let count = textureLoad(steps, vec2i(0), 0).r;
        return vec4f(textureLoad(tinted, vec2i(0), 0).rgb, f32(count) / 255.0);
    }";

#[test]
fn values_and_named_outputs_reach_the_shader() {
    with_every_api(&[("tint", TINT), ("count", COUNT)], |studio| {
        let tint = json!({
            "kind": "shader.fullscreen",
            "settings": { "shader": "tint", "outputs": { "steps": { "format": "r32uint" } } },
            "values": {
                "strength": { "parameter": "strength" },
                "tint": [1.0, 0.4, 0.2],
                "steps": 77
            }
        });
        let inputs = json!({ "steps": "tint.steps", "tinted": "tint.tinted" });
        let pipeline = json!({
            "version": 1,
            "parameters": { "strength": 1.0 },
            "nodes": { "tint": tint, "count": shader("count", inputs) },
            "output": "count.color"
        });
        studio.load(pipeline.clone()).unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [255, 102, 51, 77]);

        let half = Value::Number(0.5);
        studio.set("strength", half).unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [128, 51, 26, 77]);
        studio.load(pipeline).unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [128, 51, 26, 77]);

        let wrong = studio.set("strength", Value::Bool(true));
        assert!(wrong.is_err());
        let unknown = studio.set("size", Value::Number(1.0));
        assert!(unknown.is_err());
    });
}

#[test]
fn a_shader_can_be_turned_off() {
    with_every_api(&[("gradient", GRADIENT), ("invert", INVERT)], |studio| {
        let mut invert = shader("invert", json!({ "source": "gradient.color" }));
        invert["when"] = json!("inverted");
        invert["bypass"] = json!({ "color": "source" });
        studio
            .load(json!({
                "version": 1,
                "parameters": { "inverted": false },
                "nodes": { "gradient": shader("gradient", json!({})), "invert": invert },
                "output": "invert.color"
            }))
            .unwrap();
        for (on, expected) in [
            (false, [16, 32, 0, 255]),
            (true, [239, 223, 255, 255]),
            (false, [16, 32, 0, 255]),
        ] {
            let on = Value::Bool(on);
            studio.set("inverted", on).unwrap();
            studio.render();
            assert_close(studio.pixel(0, 0), expected);
        }
    });
}

/// Values that are given together are refused together, even if one alone would have
/// worked.
#[test]
fn a_switch_that_would_break_the_pipeline_is_refused() {
    with_every_api(&[("gradient", GRADIENT), ("invert", INVERT)], |studio| {
        let mut plain = shader("gradient", json!({}));
        plain["when"] = json!("plain");
        let mut invert = shader("invert", json!({ "source": "plain.color" }));
        invert["when"] = json!("inverted");
        invert["bypass"] = json!({ "color": "source" });
        let nodes = json!({
            "plain": plain,
            "invert": invert,
        });
        studio
            .load(json!({
                "version": 1,
                "parameters": { "plain": true, "inverted": true },
                "nodes": nodes,
                "output": "invert.color"
            }))
            .unwrap();
        assert!(studio.set("plain", Value::Bool(false)).is_err());
        let off = [
            ("plain", Value::Bool(false)),
            ("inverted", Value::Bool(false)),
        ];
        assert!(
            studio
                .renderer
                .set_parameters(studio.engine.world(), off)
                .is_err()
        );
        studio.render();
        assert_close(studio.pixel(0, 0), [239, 223, 255, 255]);
    });
}

/// Pipeline whose last pass can be turned off.
///
/// # Arguments
///
/// * `node` - The last pass.
/// * `bypass` - Whether what it reads then replaces it. If not, there is no image without it.
fn with_switch(node: serde_json::Value, bypass: bool) -> serde_json::Value {
    let mut node = node;
    node["when"] = json!("on");
    if bypass {
        node["bypass"] = json!({ "color": "source" });
    }
    json!({
        "version": 1,
        "parameters": { "on": true },
        "nodes": { "gradient": shader("gradient", json!({})), "last": node },
        "output": "last.color"
    })
}

/// The second pipeline shows nothing without its last pass.
#[test]
fn a_switch_of_another_pipeline_does_not_prevent_loading() {
    with_every_api(&[("gradient", GRADIENT), ("invert", INVERT)], |studio| {
        let invert = shader("invert", json!({ "source": "gradient.color" }));
        studio.load(with_switch(invert.clone(), true)).unwrap();
        studio.set("on", Value::Bool(false)).unwrap();
        studio.load(with_switch(invert, false)).unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [239, 223, 255, 255]);
    });
}

const COPY_TWICE: &str = "
    @group(0) @binding(0) var source: texture_2d<f32>;

    struct Copies {
        @location(0) color: vec4f,
        @location(1) other: vec4f,
    }

    @fragment fn main() -> Copies {
        let color = textureLoad(source, vec2i(0), 0);
        return Copies(color, color);
    }";

#[test]
fn a_node_is_tried_when_it_is_turned_on() {
    with_every_api(&[("gradient", GRADIENT), ("copy", COPY_TWICE)], |studio| {
        let mut wrong = shader("copy", json!({ "source": "gradient.color" }));
        wrong["settings"]["outputs"]["other"] = json!({ "format": "rgba8uint" });
        let mut pipeline = with_switch(wrong, true);
        pipeline["parameters"]["on"] = json!(false);
        studio.load(pipeline).unwrap();
        let errors = studio.set("on", Value::Bool(true)).unwrap_err();
        assert_eq!(errors[0].node.as_deref(), Some("last"));
        studio.render();
        assert_close(studio.pixel(0, 0), [16, 32, 0, 255]);
    });
}

#[test]
fn a_switch_works_after_a_size_that_does_not() {
    with_every_api(&[("gradient", GRADIENT), ("invert", INVERT)], |studio| {
        let invert = shader("invert", json!({ "source": "gradient.color" }));
        studio.load(with_switch(invert, true)).unwrap();
        assert!(studio.render_at([1_000_000, 4]).is_err());
        studio.set("on", Value::Bool(false)).unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [16, 32, 0, 255]);
    });
}

#[test]
fn a_broken_shader_leaves_the_previous_pipeline_in_place() {
    let broken = "@fragment fn main() -> @location(0) vec4f { return missing; }";
    with_every_api(&[("gradient", GRADIENT), ("broken", broken)], |studio| {
        let pipeline = |path| {
            json!({
                "version": 1,
                "nodes": { "pass": shader(path, json!({})) },
                "output": "pass.color"
            })
        };
        studio.load(pipeline("gradient")).unwrap();
        studio.render();
        let errors = studio.load(pipeline("broken")).unwrap_err();
        assert_eq!(errors[0].node.as_deref(), Some("pass"));
        let message = errors[0].to_string();
        assert!(
            message.contains("missing") && message.contains("broken:1"),
            "{message}"
        );
        let errors = studio.load(pipeline("nowhere")).unwrap_err();
        assert!(errors[0].to_string().contains("nowhere does not exist"));
        studio.render();
        assert_close(studio.pixel(0, 0), [16, 32, 0, 255]);
    });
}

/// Everything a shader can get wrong without being invalid WGSL.
#[test]
fn unsupported_shaders_are_explained() {
    let cases = [
        ("fn helper() {}", "exactly one `@fragment`"),
        ("@fragment fn main() {}", "must return a color"),
        (
            "@group(1) @binding(0) var image: texture_2d<f32>;
             @fragment fn main() -> @location(0) vec4f { return textureLoad(image, vec2i(0), 0); }",
            "`image` must be in group 0",
        ),
        (
            "@group(0) @binding(0) var image: texture_3d<f32>;
             @fragment fn main() -> @location(0) vec4f { return textureLoad(image, vec3i(0), 0); }",
            "the type of `image` is not supported",
        ),
        (
            "@group(0) @binding(0) var<uniform> color: vec4f;
             @fragment fn main() -> @location(0) vec4f { return color; }",
            "`color` must be a struct",
        ),
        (
            "@fragment fn main() -> @location(0) vec4u { return vec4u(1); }",
            "`color` needs a format",
        ),
        (
            "@fragment fn main() -> @location(4000000000) vec4f { return vec4f(1.0); }",
            "`color` has a `@location` that is too large",
        ),
    ];
    for (source, expected) in cases {
        with_every_api(&[("case", source)], |studio| {
            let node = json!({ "kind": "shader.fullscreen", "settings": { "shader": "case" } });
            let pipeline = json!({ "version": 1, "nodes": { "a": node }, "output": "a.color" });
            let message = studio.load(pipeline).unwrap_err()[0].to_string();
            assert!(message.contains(expected), "{message}");
        });
    }
}
