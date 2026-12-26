use crate::COLOR;
use bytemuck::{Pod, Zeroable, bytes_of};
use engine_api::ecs::Definition;
use render_api::wgpu::util::{BufferInitDescriptor, DeviceExt};
use render_api::wgpu::{
    BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BlendState,
    Buffer, BufferUsages, Color, ColorTargetState, DepthStencilState, PipelineLayoutDescriptor,
    RenderPassDescriptor, ShaderModuleDescriptor, ShaderSource, TextureFormat,
};
use render_api::{
    CreateContext, NodeDesc, NodeKind, OutputPort, PassContext, PrepareContext, RenderError,
    RenderNode,
};
use scene_render_types::{
    MESH_SHADER, MeshPass, MeshPipelines, SURFACE_SHADER, SceneMeshes, SceneView, closest_depth,
    material_layout,
};
use serde::Deserialize;

const DEPTH: TextureFormat = TextureFormat::Depth32Float;

/// How many lights there can be. The shader has the same number.
const MOST_LIGHTS: usize = 4;

/// Creates a [`StudioNode`].
pub struct StudioKind;

/// The studio. The colors are linear.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    background: [f32; 3],
    /// The color of every surface, instead of the materials. Nothing is then seen through.
    #[serde(default)]
    clay: Option<[f32; 3]>,
    /// The light from the top.
    sky: [f32; 3],
    /// The light from the bottom.
    ground: [f32; 3],
    lights: Vec<Light>,
    /// The lights turn with the eye. Their directions are then to its right, up, and towards it.
    follows_eye: bool,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Light {
    /// Towards the light, of any length.
    direction: [f32; 3],
    color: [f32; 3],
}

/// Same layout as in WGSL.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StudioUniform {
    sky: [f32; 4],
    ground: [f32; 4],
    clay: [f32; 4],
    lights: [[[f32; 4]; 2]; MOST_LIGHTS],
    follows_eye: [f32; 4],
}

impl StudioUniform {
    /// What the shader reads.
    ///
    /// # Arguments
    ///
    /// * `settings` - Those of the node.
    fn new(settings: &Settings) -> Self {
        let wide = |[x, y, z]: [f32; 3], last| [x, y, z, last];
        let mut lights = [[[0.0; 4]; 2]; MOST_LIGHTS];
        for (place, light) in lights.iter_mut().zip(&settings.lights) {
            let length = light.direction.iter().map(|it| it * it).sum::<f32>().sqrt();
            let direction = light.direction.map(|it| it / length);
            *place = [wide(direction, 0.0), wide(light.color, 0.0)];
        }
        Self {
            sky: wide(settings.sky, 0.0),
            ground: wide(settings.ground, 0.0),
            clay: settings.clay.map_or([0.0; 4], |clay| wide(clay, 1.0)),
            lights,
            follows_eye: [f32::from(settings.follows_eye), 0.0, 0.0, 0.0],
        }
    }
}

impl NodeKind for StudioKind {
    fn id(&self) -> &str {
        "debug.studio"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let settings: Settings = context.settings()?;
        if settings.lights.len() > MOST_LIGHTS {
            let message = format!("a studio has at most {MOST_LIGHTS} lights");
            return Err(RenderError::new(message));
        }
        if settings.lights.iter().any(|it| it.direction == [0.0; 3]) {
            return Err(RenderError::new("a light of the studio has no direction"));
        }
        Ok(Box::new(StudioNode {
            settings,
            gpu: None,
        }))
    }
}

/// Draws every object in the light of a studio, whatever the lights of the scene.
struct StudioNode {
    settings: Settings,
    gpu: Option<GpuObjects>,
}

struct GpuObjects {
    layout: BindGroupLayout,
    /// Holds a [`StudioUniform`].
    studio: Buffer,
    /// What hides the rest.
    solid: MeshPipelines,
    /// What is seen through. It does not hide anything, whatever the order.
    blended: MeshPipelines,
}

impl RenderNode for StudioNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            outputs: vec![
                OutputPort::attachment("color", COLOR),
                OutputPort::attachment("depth", DEPTH),
            ],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<SceneMeshes>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let device = context.device;
        let label = "studio";
        let sources = [MESH_SHADER, SURFACE_SHADER, include_str!("studio.wgsl")];
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some(label),
            source: ShaderSource::Wgsl(sources.concat().into()),
        });
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &[0, 1].map(SceneView::entry),
        });
        let pass_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(&layout), Some(&material_layout(device))],
            immediate_size: 0,
        });
        let solid = MeshPass {
            is_back_first: false,
            label,
            layout: &pass_layout,
            shader: &shader,
            fragment: "fragment",
            targets: &[Some(COLOR.into())],
            depth: Some(closest_depth(DEPTH)),
        };
        let blended = MeshPass {
            label: "studio blended",
            targets: &[Some(ColorTargetState {
                blend: Some(BlendState::ALPHA_BLENDING),
                ..COLOR.into()
            })],
            depth: Some(DepthStencilState {
                depth_write_enabled: Some(false),
                ..closest_depth(DEPTH)
            }),
            is_back_first: true,
            ..solid
        };
        let studio = device.create_buffer_init(&BufferInitDescriptor {
            label: Some(label),
            contents: bytes_of(&StudioUniform::new(&self.settings)),
            usage: BufferUsages::UNIFORM,
        });
        self.gpu = Some(GpuObjects {
            solid: MeshPipelines::new(device, &solid),
            blended: MeshPipelines::new(device, &blended),
            layout,
            studio,
        });
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let view = context.scene::<SceneView>();
        let scene = view.zip(context.scene::<SceneMeshes>());
        let [r, g, b] = self.settings.background.map(f64::from);
        let color = context.cleared("color", Color { r, g, b, a: 1.0 });
        let depth = context.depth("depth", Some(0.0));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("studio"),
            color_attachments: &[Some(color)],
            depth_stencil_attachment: Some(depth),
            ..RenderPassDescriptor::default()
        });
        let Some((view, meshes)) = scene else {
            return;
        };
        let buffers = [(0, &view.buffer), (1, &gpu.studio)];
        let group = context.device.create_bind_group(&BindGroupDescriptor {
            label: Some("studio"),
            layout: &gpu.layout,
            entries: &buffers.map(|(binding, buffer)| BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            }),
        });
        pass.set_bind_group(0, &group, &[]);
        if self.settings.clay.is_some() {
            gpu.solid.draw_all(&mut pass, meshes, context.counts);
            return;
        }
        gpu.solid.draw_solid(&mut pass, meshes, context.counts);
        gpu.blended.draw_blended(&mut pass, meshes, context.counts);
    }
}
