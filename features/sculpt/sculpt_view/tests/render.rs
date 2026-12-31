//! Draws the mask and the groups of a cube with every graphics API of the machine.

use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh};
use engine::Engine;
use engine_api::ecs::Entity;
use engine_api::{Assets, Command, Tasks};
use glam::{Quat, Vec3};
use mesh_testing::{cube, grid};
use render::{Gpu, Renderer, ShaderFolder};
use render_api::Pipeline;
use scene_types::{Camera, DrawnMeshes, Mesh, Transform};
use sculpt_types::{DrawnValues, ShownGroups, ShownMask};
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;
use std::time::Duration;

const SIZE: [u32; 2] = [200, 200];
const BELOW: &str = include_str!("../../../debug_view/debug_view_editor/src/unlit.json");
const MASK: &str = include_str!("../../sculpt_editor/src/mask.json");
const GROUPS: &str = include_str!("../../sculpt_editor/src/groups.json");

/// A cube in front of the camera.
struct Studio {
    gpu: &'static Gpu,
    engine: Engine,
    renderer: Renderer,
    object: Entity,
}

impl Studio {
    /// Prepares the scene.
    ///
    /// # Arguments
    ///
    /// * `gpu` - What draws it.
    fn new(gpu: &'static Gpu) -> Self {
        Self::with(gpu, cube(), Transform::default())
    }

    /// The same with another mesh.
    ///
    /// # Arguments
    ///
    /// * `gpu` - What draws it.
    /// * `mesh` - The mesh.
    /// * `place` - Where it is.
    fn with(gpu: &'static Gpu, mesh: EditMesh, place: Transform) -> Self {
        let mut engine = Engine::default();
        let plugins = [
            &scene::ENGINE_PLUGIN,
            &modeling::ENGINE_PLUGIN,
            &overlay::ENGINE_PLUGIN,
            &debug_view::ENGINE_PLUGIN,
            &sculpt_view::ENGINE_PLUGIN,
        ];
        let plugins = plugins.map(|plugin| (plugin.create)()).into();
        engine.install(plugins).expect("the plugins start");
        let world = engine.world_mut();
        let eye = Transform::at(Vec3::Z * 6.0).looking_at(Vec3::ZERO);
        world.spawn((Camera::default(), eye)).unwrap();
        let replace = Box::new(ReplaceMesh::new("cube", mesh));
        replace.apply(world).unwrap();
        let source = EditableMesh {
            path: "cube".to_owned(),
        };
        let object = world.spawn((source, place)).unwrap();
        let mut pipeline = Pipeline::from_text(BELOW).expect("the pipeline is valid");
        for (name, overlay) in [("groups", GROUPS), ("mask", MASK)] {
            let overlay = Pipeline::from_text(overlay).expect("the overlay is valid");
            pipeline.add_overlay(name, &overlay).unwrap();
        }
        let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
        let loaded = renderer.load(pipeline, engine.world(), &ShaderFolder::new("."), SIZE);
        loaded.expect("the pipeline works");
        let mut studio = Self {
            gpu,
            engine,
            renderer,
            object,
        };
        studio.update();
        studio
    }

    /// Lets the engine prepare what is drawn.
    fn update(&mut self) {
        for _ in 0..4 {
            self.engine.update(Duration::ZERO);
            self.engine.world().resource::<Tasks>().unwrap().wait();
        }
    }

    /// Puts a cube far behind the object.
    fn add_wall(&mut self) {
        let world = self.engine.world_mut();
        let path = "wall".to_owned();
        let replace = Box::new(ReplaceMesh::new(&path, cube()));
        replace.apply(world).unwrap();
        let place = Transform::at(Vec3::Z * -4.0);
        world.spawn((EditableMesh { path }, place)).unwrap();
        self.update();
    }

    /// The name of the mesh that is drawn, with the mesh.
    fn mesh(&self) -> (String, Mesh) {
        let world = self.engine.world();
        let drawn = world.get::<DrawnMeshes>(self.object).unwrap();
        let name = drawn.0[0].mesh.clone();
        let assets = world.resource::<Assets>().unwrap();
        let mesh = assets.get::<Mesh>(&name).unwrap().clone();
        (name, mesh)
    }

    /// The mask of the vertices that are drawn.
    ///
    /// # Arguments
    ///
    /// * `value` - Gives the one of a vertex, from its height.
    fn mask(&self, value: impl Fn(f32) -> f32) -> DrawnValues<f32> {
        let (name, mesh) = self.mesh();
        let heights = mesh.vertices().iter().map(|it| it.position[1]);
        let values: Vec<_> = heights.map(value).collect();
        DrawnValues::new(name, &values)
    }

    /// Draws a frame with a mask, see [`frame`](Self::frame).
    ///
    /// # Arguments
    ///
    /// * `mask` - The mask to show, if any.
    /// * `lines` - From the top.
    fn draw<const N: usize>(
        &mut self,
        mask: Option<&DrawnValues<f32>>,
        lines: [usize; N],
    ) -> [[u8; 3]; N] {
        let settings = &mut self.renderer.settings;
        match mask {
            Some(mask) => settings.insert(ShownMask {
                object: self.object,
                meshes: Arc::new(vec![mask.clone()]),
            }),
            None => _ = settings.remove::<ShownMask>(),
        }
        self.frame(lines)
    }

    /// Draws a frame, and returns the colors in the middle of some of its lines.
    ///
    /// # Arguments
    ///
    /// * `lines` - From the top.
    fn frame<const N: usize>(&mut self, lines: [usize; N]) -> [[u8; 3]; N] {
        self.renderer.render(self.engine.world(), SIZE).unwrap();
        let image = self.renderer.image().unwrap();
        let image = self.gpu.read(&image.texture).unwrap();
        let width = SIZE[0] as usize;
        lines.map(|line| {
            let start = (line * width + width / 2) * 4;
            [image[start], image[start + 1], image[start + 2]]
        })
    }
}

#[test]
fn what_is_protected_is_darker() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu);
        let lines = [2, 72, 128];
        let without = studio.draw(None, lines);
        let mut mask = studio.mask(|height| height.max(0.0));
        let [outside, high, low] = studio.draw(Some(&mask), lines);
        assert_eq!(outside, without[0]);
        assert!(high[0] < low[0], "{high:?}, {low:?}");
        assert!(low[0] < without[2][0], "{low:?}, {without:?}");
        let all: Vec<_> = (0..mask.count() as u32).map(|it| (it, 1.0)).collect();
        mask.change(&all);
        let [outside, darker, low] = studio.draw(Some(&mask), lines);
        assert_eq!(outside, without[0]);
        assert!(darker[0] < high[0], "{darker:?}, {high:?}");
        assert!(low[0] < without[2][0] / 3 * 2, "{low:?}, {without:?}");
        assert_eq!(studio.draw(None, lines), without);
    }
}

/// The mesh of an object can change just before its mask does.
#[test]
fn a_mask_of_another_size_is_not_drawn() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu);
        let lines = [2, 72, 128];
        let without = studio.draw(None, lines);
        let whole = studio.mask(|_| 1.0);
        for count in [0, 2, whole.count() + 1] {
            let other = DrawnValues::new(whole.name.clone(), &vec![1.0; count]);
            assert_eq!(studio.draw(Some(&other), lines), without);
        }
        assert_ne!(studio.draw(Some(&whole), lines), without);
    }
}

#[test]
fn each_triangle_has_the_color_of_its_group() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu);
        let lines = [2, 72, 128];
        let without = studio.frame(lines);
        let (name, mesh) = studio.mesh();
        let count = mesh.indices().len() / 3;
        let colors = [[255, 0, 0, 255], [0, 255, 0, 255]];
        let mut groups = DrawnValues::new(name, &vec![colors[0]; count]);
        let mut show = |groups: &DrawnValues<[u8; 4]>| {
            studio.renderer.settings.insert(ShownGroups {
                object: studio.object,
                meshes: Arc::new(vec![groups.clone()]),
            });
            studio.frame(lines)
        };
        let [outside, red, low] = show(&groups);
        assert_eq!(outside, without[0]);
        assert_eq!([red, low], [[255, 0, 0]; 2]);
        let all: Vec<_> = (0..count as u32).map(|index| (index, colors[1])).collect();
        groups.change(&all[1..]);
        let mixed = show(&groups);
        groups.change(&all);
        assert_eq!(show(&groups)[1..], [[0, 255, 0]; 2]);
        assert!(mixed[1..].contains(&[0, 255, 0]));
        let short = DrawnValues::new(groups.name.clone(), &[colors[0]]);
        assert_eq!(show(&short), without);
    }
}

/// The scene does not draw the back of a mesh, so nothing goes over what is behind it.
#[test]
fn the_mask_and_the_groups_are_only_on_the_front() {
    let front = Transform {
        translation: Vec3::new(-1.0, 1.0, 0.0),
        rotation: Quat::from_rotation_x(FRAC_PI_2),
        ..Transform::default()
    };
    let back = Transform {
        translation: Vec3::new(-1.0, -1.0, 0.0),
        rotation: Quat::from_rotation_x(-FRAC_PI_2),
        ..Transform::default()
    };
    let mirrored = |place: Transform| Transform {
        translation: place.translation * Vec3::new(-1.0, 1.0, 1.0),
        scale: Vec3::new(-1.0, 1.0, 1.0),
        ..place
    };
    let places = [
        (front, true),
        (mirrored(front), true),
        (back, false),
        (mirrored(back), false),
    ];
    for gpu in render_testing::all() {
        for (place, is_drawn) in places {
            let mut studio = Studio::with(gpu, grid(2), place);
            studio.add_wall();
            let without = studio.draw(None, [90]);
            let mask = studio.mask(|_| 1.0);
            let with = studio.draw(Some(&mask), [90]);
            assert_eq!(with != without, is_drawn, "{with:?}, {without:?}");
            let (name, mesh) = studio.mesh();
            let count = mesh.indices().len() / 3;
            let groups = DrawnValues::new(name, &vec![[255, 0, 0, 255]; count]);
            studio.renderer.settings.insert(ShownGroups {
                object: studio.object,
                meshes: Arc::new(vec![groups]),
            });
            let with = studio.draw(None, [90]);
            assert_eq!(with != without, is_drawn, "{with:?}, {without:?}");
        }
    }
}
