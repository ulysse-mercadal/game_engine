//! Draws over a plain image with every graphics API of the machine.

use engine::Engine;
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, LogicPlugin, LogicRegistrar, Manifest};
use glam::Vec3;
use render::{Gpu, Renderer, ShaderFolder};
use render_api::wgpu::{Color, RenderPassDescriptor, TextureFormat};
use render_api::{
    CreateContext, Format, NodeDesc, NodeKind, Output, OutputPort, PassContext, Pipeline,
    PrepareContext, RenderError, RenderNode, RenderNodes, Size, TextureDesc, TextureWrite,
};
use scene_render_types::Highlight;
use scene_types::{Camera, Mesh, MeshInstance, Transform};
use std::time::Duration;

const SIZE: [u32; 2] = [200, 200];
const PLAIN: [u8; 3] = [0, 0, 0];

/// Fills the image with black.
struct Plain;

impl LogicPlugin for Plain {
    fn manifest(&self) -> Manifest {
        Manifest::new("plain", "1.0.0")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<RenderNodes>(Box::new(Plain));
    }
}

impl NodeKind for Plain {
    fn id(&self) -> &str {
        "plain"
    }

    fn create(&self, _: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        Ok(Box::new(Plain))
    }
}

impl RenderNode for Plain {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            outputs: vec![OutputPort {
                name: "color".to_owned(),
                content: Output::Texture(TextureDesc {
                    format: Format::Exact(TextureFormat::Rgba8Unorm),
                    size: Size::Viewport { scale: 1.0 },
                    write: TextureWrite::Attachment,
                }),
            }],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, _: &PrepareContext) -> Result<(), RenderError> {
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let color = context.cleared("color", Color::BLACK);
        drop(context.encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(color)],
            ..RenderPassDescriptor::default()
        }));
    }
}

struct Studio {
    gpu: &'static Gpu,
    engine: Engine,
    renderer: Renderer,
}

impl Studio {
    /// Looks at the origin, with one of the overlays.
    fn new(gpu: &'static Gpu, overlay: &str, from: Vec3) -> Self {
        let mut engine = Engine::default();
        let plugins = vec![
            Box::new(Plain) as Box<dyn LogicPlugin>,
            (scene::ENGINE_PLUGIN.create)(),
            (overlay::ENGINE_PLUGIN.create)(),
        ];
        engine.install(plugins).expect("the plugins start");
        let assets = engine.world().resource_mut::<Assets>();
        assets.unwrap().insert("cube", Mesh::cuboid(Vec3::ONE));
        let camera = Transform::at(from).looking_at(Vec3::ZERO);
        let camera = engine.world_mut().spawn((Camera::default(), camera));
        camera.expect("the world has room");

        let plain = r#"{
            "version": 1,
            "nodes": { "plain": { "kind": "plain" } },
            "output": "plain.color"
        }"#;
        let mut pipeline = Pipeline::from_text(plain).expect("the pipeline is valid");
        let overlay = Pipeline::from_text(overlay).expect("the overlay is valid");
        pipeline.add_overlay("overlay", &overlay);
        let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
        let loaded = renderer.load(pipeline, engine.world(), &ShaderFolder::new("."), SIZE);
        loaded.expect("the pipeline works");
        Self {
            gpu,
            engine,
            renderer,
        }
    }

    fn cube(&mut self, place: Vec3) -> Entity {
        let mesh = MeshInstance {
            mesh: "cube".to_owned(),
            ..MeshInstance::default()
        };
        let cube = self.engine.world_mut().spawn((mesh, Transform::at(place)));
        cube.expect("the world has room")
    }

    fn render(&mut self) -> Image {
        let failures = self.engine.update(Duration::ZERO);
        assert!(failures.is_empty(), "{failures:?}");
        let result = self.renderer.render(self.engine.world(), SIZE);
        result.expect("the frame is drawn");
        let image = self.renderer.image().expect("an image was drawn");
        Image(self.gpu.read(&image.texture).expect("the pixels are read"))
    }
}

struct Image(Vec<u8>);

impl Image {
    fn at(&self, [x, y]: [u32; 2]) -> [u8; 3] {
        let start = (y * SIZE[0] + x) as usize * 4;
        self.0[start..start + 3].try_into().unwrap()
    }

    /// The colors from the left to the middle of the image, without repetition.
    fn towards_center(&self) -> Vec<[u8; 3]> {
        let mut colors: Vec<_> = (0..=SIZE[0] / 2).map(|x| self.at([x, 100])).collect();
        colors.dedup();
        colors
    }
}

const GRID: &str = include_str!("../../overlay_editor/src/grid.json");
const OUTLINE: &str = include_str!("../../overlay_editor/src/outline.json");

/// Green, at least almost.
fn is_green([r, g, b]: [u8; 3]) -> bool {
    g > 100 && r < 30 && b < 60
}

#[test]
fn a_line_goes_around_what_is_selected_and_its_children() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, OUTLINE, Vec3::Z * 5.0);
        let cube = studio.cube(Vec3::ZERO);
        let parent = studio.engine.world_mut().spawn(()).unwrap();
        let world = studio.engine.world_mut();
        world.insert(cube, ChildOf(parent)).unwrap();
        assert_eq!(studio.render().towards_center(), [PLAIN]);

        studio.renderer.settings.insert(Highlight {
            selected: vec![parent],
            hovered: Some(cube),
        });
        let image = studio.render();
        let colors = image.towards_center();
        // The selection is drawn over what is under the mouse.
        assert!(colors.iter().any(|color| is_green(*color)), "{colors:?}");
        assert!(!colors.contains(&[255; 3]), "{colors:?}");
        assert_eq!(image.at([100, 100]), PLAIN);

        studio.renderer.settings.insert(Highlight {
            selected: Vec::new(),
            hovered: Some(cube),
        });
        assert!(studio.render().towards_center().contains(&[255; 3]));
    }
}

#[test]
fn a_selected_object_is_seen_behind_another() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, OUTLINE, Vec3::Z * 5.0);
        studio.cube(Vec3::Z);
        let behind = studio.cube(Vec3::Z * -2.0);
        studio.renderer.settings.insert(Highlight {
            selected: vec![behind],
            hovered: None,
        });
        let colors = studio.render().towards_center();
        assert!(colors.iter().any(|color| is_green(*color)), "{colors:?}");
    }
}

#[test]
fn the_grid_has_colored_axes_and_goes_behind_objects() {
    for gpu in render_testing::all() {
        // From above, a bit in front.
        let mut studio = Studio::new(gpu, GRID, Vec3::new(0.0, 8.0, 0.01));
        let image = studio.render();
        let [x_axis, z_axis] = [image.at([60, 100]), image.at([100, 60])];
        assert!(x_axis[0] > 150 && x_axis[0] > x_axis[2], "{x_axis:?}");
        assert!(z_axis[2] > 150 && z_axis[2] > z_axis[0], "{z_axis:?}");
        let between = image.at([110, 90]);
        assert_eq!(between, PLAIN);

        studio.cube(Vec3::Y);
        let image = studio.render();
        assert_eq!(image.at([100, 100]), PLAIN);
        assert_ne!(image.at([60, 100]), PLAIN);
    }
}

#[test]
fn the_grid_is_empty_above_the_horizon() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, GRID, Vec3::new(0.0, 0.5, 8.0));
        let image = studio.render();
        for x in (0..SIZE[0]).step_by(20) {
            assert_eq!(image.at([x, 40]), PLAIN);
        }
    }
}
