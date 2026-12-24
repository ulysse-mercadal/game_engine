//! Draws small images with every graphics API of the machine and checks the pixels.

use engine::Engine;
use engine_api::Extensions;
use render::{Gpu, GraphError, Renderer};
use render_api::wgpu::Backends;
use render_api::{Pipeline, RenderError, ShaderSource, Value};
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
    fn load(&mut self, pipeline: serde_json::Value) -> Result<(), Vec<GraphError>> {
        let pipeline = Pipeline::from_text(&pipeline.to_string()).expect("a valid file");
        let extensions = self.engine.world().resource::<Extensions>();
        let extensions = extensions.expect("the engine has extensions");
        self.renderer
            .load(pipeline, &extensions, &self.shaders, SIZE)
    }

    fn render(&mut self) {
        self.renderer.render(SIZE).expect("the frame is drawn");
    }

    /// Color of a pixel of the last image, for an image of 8 bits per channel.
    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let texture = &self.renderer.image().expect("an image was drawn").texture;
        let pixels = self.gpu.read(texture).expect("the pixels are read");
        let start = ((y * texture.width() + x) * 4) as usize;
        pixels[start..start + 4].try_into().expect("four channels")
    }
}

/// Runs a test with each graphics API that works here. The ones listed in
/// `ENGINE_TEST_BACKENDS` must work, so that the CI notices when it loses one.
fn with_every_api(shaders: &[(&'static str, &'static str)], test: impl Fn(&mut Studio)) {
    let required = std::env::var("ENGINE_TEST_BACKENDS").unwrap_or_default();
    let required = Backends::from_comma_list(&required);
    let mut tested = Backends::empty();
    for backend in [
        Backends::VULKAN,
        Backends::METAL,
        Backends::DX12,
        Backends::GL,
    ] {
        let Ok(gpu) = Gpu::headless(backend) else {
            continue;
        };
        let mut engine = Engine::default();
        let plugin = (shader_pass::ENGINE_PLUGIN.create)();
        engine.install(vec![plugin]).expect("the plugin starts");
        test(&mut Studio {
            renderer: Renderer::new(gpu.device.clone(), gpu.queue.clone()),
            gpu,
            engine,
            shaders: Shaders(shaders.iter().copied().collect()),
        });
        tested |= backend;
    }
    assert!(!tested.is_empty(), "no graphics API works on this machine");
    assert!(
        tested.contains(required),
        "only {tested:?} works, not {required:?}"
    );
}

fn assert_close(actual: [u8; 4], expected: [u8; 4]) {
    let close = actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1);
    assert!(close, "{actual:?} instead of {expected:?}");
}

/// Node that writes 8 bits per channel.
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
        // Pixels are sampled at their center: the first one is at 1/16 and 1/8.
        assert_close(studio.pixel(0, 0), [239, 223, 255, 255]);
        assert_close(studio.pixel(7, 3), [16, 32, 255, 255]);
    });
}

const ACCUMULATE: &str = "
    @group(0) @binding(0) var history: texture_2d<f32>;

    @fragment fn main(@builtin(position) position: vec4f) -> @location(0) vec4f {
        return textureLoad(history, vec2i(position.xy), 0) + vec4f(0.2);
    }";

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
        // Loading the same pipeline again, as after a change of shader, keeps it.
        studio.load(pipeline).unwrap();
        studio.render();
        assert_close(studio.pixel(3, 2), [204; 4]);
        // With another size, there is nothing to continue from.
        studio.renderer.render([16, 16]).unwrap();
        assert_close(studio.pixel(12, 12), [51; 4]);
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
        // Red comes from the first pixel, green and blue tell the iterations.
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
        studio.renderer.set_parameter("strength", half).unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [128, 51, 26, 77]);
        studio.load(pipeline).unwrap();
        studio.render();
        assert_close(studio.pixel(0, 0), [128, 51, 26, 77]);

        let wrong = studio.renderer.set_parameter("strength", Value::Bool(true));
        assert!(wrong.is_err());
        let unknown = studio.renderer.set_parameter("size", Value::Number(1.0));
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
            studio.renderer.set_parameter("inverted", on).unwrap();
            studio.render();
            assert_close(studio.pixel(0, 0), expected);
        }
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
