use crate::edges::SceneEdges;
use crate::wireframe::{NoSettings, draw_lines, lines_pipeline};
use engine_api::ecs::Definition;
use render_api::wgpu::{
    BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, BlendState, Color, ColorTargetState,
    ColorWrites, RenderPassDescriptor, RenderPipeline, ShaderStages, TextureSampleType,
    TextureView, TextureViewDimension,
};
use render_api::{
    CreateContext, Format, InputKind, InputPort, NodeDesc, NodeKind, Output, OutputPort,
    PassContext, PortResource, PrepareContext, RenderError, RenderNode, Size, TextureDesc,
    TextureKind, TextureWrite,
};
use scene_render_types::{CopyImage, SceneMeshes, SceneView};

const COLOR: &str = "color";
const DEPTH: &str = "depth";

/// Creates a [`WiresNode`].
pub struct WiresKind;

impl NodeKind for WiresKind {
    fn id(&self) -> &str {
        "debug.wires"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let NoSettings {} = context.settings()?;
        Ok(Box::new(WiresNode::default()))
    }
}

/// Draws the sides of the triangles over an image, where no surface hides them. `depth` is the one of the scene.
#[derive(Default)]
struct WiresNode {
    gpu: Option<GpuObjects>,
}

struct GpuObjects {
    /// Copies the image below.
    copy: CopyImage,
    layout: BindGroupLayout,
    lines: RenderPipeline,
}

/// A texture that the node reads. A depth is read as a plain number too, since OpenGL cannot load a pixel of a depth.
///
/// # Arguments
///
/// * `name` - The name of the port.
fn input(name: &str) -> InputPort {
    InputPort {
        name: name.to_owned(),
        kind: InputKind::Texture(TextureKind::Float),
        optional: false,
    }
}

impl RenderNode for WiresNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            inputs: vec![input(COLOR), input(DEPTH)],
            outputs: vec![OutputPort {
                name: COLOR.to_owned(),
                content: Output::Texture(TextureDesc {
                    format: Format::Input(COLOR.to_owned()),
                    size: Size::Input {
                        input: COLOR.to_owned(),
                        scale: 1.0,
                    },
                    write: TextureWrite::Attachment,
                }),
            }],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<SceneMeshes>(),
                Definition::resource::<SceneEdges>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let format = context.output(COLOR).and_then(|port| port.texture());
        let format = format.ok_or_else(|| RenderError::new("there is no image to draw over"))?;
        let device = context.device;
        let depth = BindGroupLayoutEntry {
            binding: 1,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: false },
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("wires"),
            entries: &[SceneView::entry(0), depth],
        });
        let target = ColorTargetState {
            format,
            blend: Some(BlendState::ALPHA_BLENDING),
            write_mask: ColorWrites::COLOR,
        };
        let shader = include_str!("wires.wgsl");
        self.gpu = Some(GpuObjects {
            copy: CopyImage::new(device, format),
            lines: lines_pipeline(device, "wires", shader, &layout, target),
            layout,
        });
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let [below, depth] = [COLOR, DEPTH].map(|name| texture(context, name));
        let copied = gpu.copy.bind(context.device, below);
        let scene = context.scene::<SceneView>();
        let scene = scene.zip(context.scene::<SceneMeshes>());
        let edges = context.scene::<SceneEdges>();
        let color = context.cleared(COLOR, Color::BLACK);
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("wires"),
            color_attachments: &[Some(color)],
            ..RenderPassDescriptor::default()
        });
        gpu.copy.draw(&mut pass, &copied);
        context.counts.add(1);
        let (Some((view, meshes)), Some(edges)) = (scene, edges) else {
            return;
        };
        let group = context.device.create_bind_group(&BindGroupDescriptor {
            label: Some("wires"),
            layout: &gpu.layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: view.buffer.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(depth),
                },
            ],
        });
        pass.set_pipeline(&gpu.lines);
        pass.set_bind_group(0, &group, &[]);
        draw_lines(&mut pass, meshes, edges, context.counts);
    }
}

/// The texture that is linked to a port.
///
/// # Arguments
///
/// * `context` - What the node can use.
/// * `name` - The name of the port.
///
/// # Panics
///
/// Panics if nothing is linked to it.
fn texture<'a>(context: &PassContext<'a>, name: &str) -> &'a TextureView {
    match context.input(name) {
        Some(PortResource::Texture { view, .. }) => view,
        _ => panic!("nothing is linked to `{name}`"),
    }
}
