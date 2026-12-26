//! Draws over a plain image with every graphics API of the machine.

use engine::Engine;
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, LogicPlugin, LogicRegistrar, Manifest};
use glam::{Affine3A, Vec3};
use render::{Gpu, Renderer, ShaderFolder};
use render_api::wgpu::{Color, RenderPassDescriptor, TextureFormat};
use render_api::{
    CreateContext, Format, InputKind, InputPort, Lens, NodeDesc, NodeKind, Output, OutputPort,
    PassContext, Pipeline, PrepareContext, RenderError, RenderNode, RenderNodes, Size, TextureDesc,
    TextureKind, TextureWrite, Viewpoint,
};
use scene_render_types::Highlight;
use scene_types::{Camera, Material, Mesh, MeshInstance, Transform, Transparency};
use serde::Deserialize;
use std::time::Duration;

const SIZE: [u32; 2] = [200, 200];
const PLAIN: [u8; 3] = [0, 0, 0];

/// Fills an image with black. It can look at the one of the previous frame.
struct Plain {
    scale: f32,
}

#[derive(Deserialize)]
struct Settings {
    scale: f32,
}

impl LogicPlugin for Plain {
    fn manifest(&self) -> Manifest {
        Manifest::new("plain", "1.0.0")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        registrar.provide::<RenderNodes>(Box::new(Self { scale: 1.0 }));
    }
}

impl NodeKind for Plain {
    fn id(&self) -> &str {
        "plain"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let Settings { scale } = context.settings()?;
        Ok(Box::new(Self { scale }))
    }
}

impl RenderNode for Plain {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            inputs: vec![InputPort {
                name: "history".to_owned(),
                kind: InputKind::Texture(TextureKind::Float),
                optional: true,
            }],
            outputs: vec![OutputPort {
                name: "color".to_owned(),
                content: Output::Texture(TextureDesc {
                    format: Format::Exact(TextureFormat::Rgba8Unorm),
                    size: Size::Viewport { scale: self.scale },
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

const PLAIN_IMAGE: &str = r#"{
    "version": 1,
    "nodes": { "plain": { "kind": "plain", "settings": { "scale": 1.0 } } },
    "output": "plain.color"
}"#;

struct Studio {
    gpu: &'static Gpu,
    engine: Engine,
    renderer: Renderer,
}

impl Studio {
    /// Looks at the origin, with one of the overlays.
    ///
    /// # Arguments
    ///
    /// * `gpu` - The card to draw with.
    /// * `overlay` - Text of the pipeline of the overlay.
    /// * `from` - Where the camera is.
    fn new(gpu: &'static Gpu, overlay: &str, from: Vec3) -> Self {
        let camera = (
            Camera::default(),
            Transform::at(from).looking_at(Vec3::ZERO),
        );
        Self::over(gpu, PLAIN_IMAGE, overlay, camera)
    }

    /// A scene seen by a camera, with one of the overlays over an image.
    ///
    /// # Arguments
    ///
    /// * `gpu` - The card to draw with.
    /// * `below` - Text of the pipeline that makes the image.
    /// * `overlay` - Text of the pipeline of the overlay.
    /// * `camera` - The camera, and where it is.
    fn over(gpu: &'static Gpu, below: &str, overlay: &str, camera: (Camera, Transform)) -> Self {
        let mut engine = Engine::default();
        let plugins = vec![
            Box::new(Plain { scale: 1.0 }) as Box<dyn LogicPlugin>,
            (scene::ENGINE_PLUGIN.create)(),
            (overlay::ENGINE_PLUGIN.create)(),
        ];
        engine.install(plugins).expect("the plugins start");
        let assets = engine.world().resource_mut::<Assets>();
        assets.unwrap().insert("cube", Mesh::cuboid(Vec3::ONE));
        let camera = engine.world_mut().spawn(camera);
        camera.expect("the world has room");

        let mut pipeline = Pipeline::from_text(below).expect("the pipeline is valid");
        let overlay = Pipeline::from_text(overlay).expect("the overlay is valid");
        let added = pipeline.add_overlay("overlay", &overlay);
        added.expect("the overlay only reads the image");
        let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
        let loaded = renderer.load(pipeline, engine.world(), &ShaderFolder::new("."), SIZE);
        loaded.expect("the pipeline works");
        Self {
            gpu,
            engine,
            renderer,
        }
    }

    /// Adds a cube.
    ///
    /// # Arguments
    ///
    /// * `place` - Where it is.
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
        Image {
            width: image.texture.width(),
            pixels: self.gpu.read(&image.texture).expect("the pixels are read"),
        }
    }
}

struct Image {
    width: u32,
    pixels: Vec<u8>,
}

impl Image {
    /// Color of a pixel.
    ///
    /// # Arguments
    ///
    /// * `x` - Column, from the left.
    /// * `y` - Row, from the top.
    fn at(&self, [x, y]: [u32; 2]) -> [u8; 3] {
        let start = (y * self.width + x) as usize * 4;
        self.pixels[start..start + 3].try_into().unwrap()
    }

    /// The colors from the left to the middle of the image, without repetition.
    fn towards_center(&self) -> Vec<[u8; 3]> {
        let mut colors: Vec<_> = (0..=self.width / 2)
            .map(|x| self.at([x, self.width / 2]))
            .collect();
        colors.dedup();
        colors
    }
}

const GRID: &str = include_str!("../../overlay_editor/src/grid.json");
const OUTLINE: &str = include_str!("../../overlay_editor/src/outline.json");

/// Green, at least almost.
///
/// # Arguments
///
/// * `r` - Red.
/// * `g` - Green.
/// * `b` - Blue.
fn is_green([r, g, b]: [u8; 3]) -> bool {
    g > 100 && r < 30 && b < 60
}

/// The selection is drawn over what is under the mouse.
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
            without: None,
        });
        let image = studio.render();
        let colors = image.towards_center();
        assert!(colors.iter().any(|color| is_green(*color)), "{colors:?}");
        assert!(!colors.contains(&[255; 3]), "{colors:?}");
        assert_eq!(image.at([100, 100]), PLAIN);

        studio.renderer.settings.insert(Highlight {
            selected: Vec::new(),
            hovered: Some(cube),
            without: None,
        });
        assert!(studio.render().towards_center().contains(&[255; 3]));

        studio.renderer.settings.insert(Highlight {
            selected: vec![parent],
            hovered: Some(cube),
            without: Some(cube),
        });
        assert_eq!(studio.render().towards_center(), [PLAIN]);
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
            without: None,
        });
        let colors = studio.render().towards_center();
        assert!(colors.iter().any(|color| is_green(*color)), "{colors:?}");
    }
}

/// The camera is above, and a bit in front.
#[test]
fn the_grid_has_colored_axes_and_goes_behind_objects() {
    for gpu in render_testing::all() {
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
fn an_object_with_holes_has_no_line_where_it_is_not_drawn() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, OUTLINE, Vec3::Z * 5.0);
        let cube = studio.cube(Vec3::ZERO);
        let invisible = Material {
            opacity: 0.0,
            transparency: Transparency::Holes(0.5),
            ..Material::default()
        };
        let assets = studio.engine.world().resource_mut::<Assets>();
        assets.unwrap().insert("", invisible);
        studio.renderer.settings.insert(Highlight {
            selected: vec![cube],
            hovered: None,
            without: None,
        });
        assert_eq!(studio.render().towards_center(), [PLAIN]);
    }
}

#[test]
fn an_overlay_follows_the_size_of_the_image() {
    for gpu in render_testing::all() {
        let half = PLAIN_IMAGE.replace("1.0", "0.5");
        let eye = Transform::at(Vec3::Z * 5.0);
        let mut studio = Studio::over(gpu, &half, OUTLINE, (Camera::default(), eye));
        let cube = studio.cube(Vec3::ZERO);
        studio.renderer.settings.insert(Highlight {
            selected: vec![cube],
            hovered: None,
            without: None,
        });
        let image = studio.render();
        assert_eq!(image.width, SIZE[0] / 2);
        let is_line = |x: &u32| image.at([*x, image.width / 2]) != PLAIN;
        let lines: Vec<_> = (0..image.width).filter(is_line).collect();
        let (left, right) = (lines[0], image.width - 1 - lines[lines.len() - 1]);
        assert!(left > 10 && left.abs_diff(right) <= 1, "{lines:?}");
    }
}

#[test]
fn a_pipeline_that_reads_its_last_image_can_have_an_overlay() {
    let below = r#"{
        "version": 1,
        "nodes": {
            "plain": {
                "kind": "plain",
                "settings": { "scale": 1.0 },
                "inputs": { "history": "plain.color@previous" }
            }
        },
        "output": "plain.color"
    }"#;
    for gpu in render_testing::all() {
        for overlay in [GRID, OUTLINE] {
            let eye = (Camera::default(), Transform::at(Vec3::Z));
            Studio::over(gpu, below, overlay, eye).render();
        }
    }
}

/// The camera is close to the ground, as when the user looks at something small. The
/// lines are at half a meter on each side of it.
#[test]
fn the_grid_stays_in_place_far_from_the_origin() {
    for gpu in render_testing::all() {
        let camera = Camera {
            near: 0.005,
            ..Camera::default()
        };
        let place = Vec3::new(500.5, 1.0, 500.5);
        let below = Vec3::new(500.5, 0.0, 500.49);
        let eye = Transform::at(place).looking_at(below);
        let mut studio = Studio::over(gpu, PLAIN_IMAGE, GRID, (camera.clone(), eye));
        let image = studio.render();
        let is_line = |x: &u32| image.at([*x, 100]) != PLAIN;
        let lines: Vec<_> = (0..SIZE[0]).filter(is_line).collect();
        let half = 100.0 * 0.5 / (camera.field_of_view / 2.0).tan();
        for expected in [100.0 - half, 100.0 + half] {
            let is_there = |x: &u32| (*x as f32 + 0.5 - expected).abs() < 1.5;
            assert!(lines.iter().any(is_there), "{lines:?}, not {expected}");
        }
        assert!(lines.len() <= 6, "{lines:?}");
    }
}

/// There are 20 pixels for each meter, and the grid is behind the eye.
#[test]
fn a_plan_seen_from_a_side_has_a_grid_that_objects_hide() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, GRID, Vec3::Z);
        studio.renderer.viewpoint = Some(Viewpoint {
            place: Affine3A::from_translation(Vec3::NEG_Z),
            lens: Lens::Orthographic {
                height: 10.0,
                far: 1000.0,
            },
            near: -1000.0,
        });
        let image = studio.render();
        let [x_axis, y_axis] = [image.at([150, 100]), image.at([100, 50])];
        assert!(x_axis[0] > 150 && x_axis[1] < x_axis[0], "{x_axis:?}");
        assert!(y_axis[1] > 100 && y_axis[2] < 60, "{y_axis:?}");
        assert_ne!(image.at([120, 50]), PLAIN);
        assert_eq!(image.at([110, 50]), PLAIN);

        studio.cube(Vec3::Z * 3.0);
        let image = studio.render();
        assert_eq!(image.at([100, 100]), PLAIN);
        assert_ne!(image.at([150, 100]), PLAIN);

        let glass = Material {
            transparency: Transparency::Blended,
            ..Material::default()
        };
        let assets = studio.engine.world().resource_mut::<Assets>();
        assets.unwrap().insert("", glass);
        assert_ne!(studio.render().at([100, 100]), PLAIN);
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
