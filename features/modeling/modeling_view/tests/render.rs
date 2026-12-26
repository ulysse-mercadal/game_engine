//! Draws the cage of a cube with every graphics API of the machine.

use edit_mesh_types::{Domain, EditMesh, EditableMesh, ReplaceMesh, names};
use engine::Engine;
use engine_api::ecs::Entity;
use engine_api::{Command, Tasks};
use glam::Vec3;
use mesh_testing::cube;
use mesh_tools_types::Selection;
use modeling_types::{EditedMesh, Findings, MeshDetails};
use render::{Gpu, Renderer, ShaderFolder};
use render_api::Pipeline;
use scene_types::{Camera, Transform};
use std::sync::Arc;
use std::time::Duration;

const SIZE: [u32; 2] = [400, 400];
const BELOW: &str = include_str!("../../../debug_view/debug_view_editor/src/unlit.json");
const CAGE: &str = include_str!("../../modeling_editor/src/cage.json");

struct Studio {
    gpu: &'static Gpu,
    engine: Engine,
    renderer: Renderer,
    object: Entity,
}

impl Studio {
    /// A cube in front of the camera. Its mesh to draw is computed in the background,
    /// so a few frames pass first.
    ///
    /// # Arguments
    ///
    /// * `gpu` - The card that draws.
    /// * `mesh` - The mesh of the cube.
    fn new(gpu: &'static Gpu, mesh: EditMesh) -> Self {
        let mut engine = Engine::default();
        let plugins = [
            &scene::ENGINE_PLUGIN,
            &modeling::ENGINE_PLUGIN,
            &overlay::ENGINE_PLUGIN,
            &debug_view::ENGINE_PLUGIN,
            &modeling_view::ENGINE_PLUGIN,
        ];
        let plugins = plugins.map(|plugin| (plugin.create)()).into();
        engine.install(plugins).expect("the plugins start");
        let world = engine.world_mut();
        let eye = Transform::at(Vec3::new(3.0, 4.0, 6.0)).looking_at(Vec3::ZERO);
        world.spawn((Camera::default(), eye)).unwrap();
        let replace = Box::new(ReplaceMesh::new("cube", mesh));
        replace.apply(world).unwrap();
        let source = EditableMesh {
            path: "cube".to_owned(),
        };
        let object = world.spawn((source, Transform::default())).unwrap();
        let mut pipeline = Pipeline::from_text(BELOW).expect("the pipeline is valid");
        let cage = Pipeline::from_text(CAGE).expect("the overlay is valid");
        pipeline.add_overlay("cage", &cage).unwrap();
        let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
        let loaded = renderer.load(pipeline, engine.world(), &ShaderFolder::new("."), SIZE);
        loaded.expect("the pipeline works");
        let mut studio = Self {
            gpu,
            engine,
            renderer,
            object,
        };
        for _ in 0..4 {
            studio.engine.update(Duration::ZERO);
            studio.engine.world().resource::<Tasks>().unwrap().wait();
        }
        studio
    }

    /// Draws a frame, and gives its pixels.
    ///
    /// # Arguments
    ///
    /// * `edited` - What is edited, if any.
    fn draw(&mut self, edited: Option<EditedMesh>) -> Vec<u8> {
        match edited {
            Some(edited) => self.renderer.settings.insert(edited),
            None => _ = self.renderer.settings.remove::<EditedMesh>(),
        }
        self.renderer.render(self.engine.world(), SIZE).unwrap();
        let image = self.renderer.image().unwrap();
        self.gpu.read(&image.texture).unwrap()
    }

    /// What tells the renderer that the cube is edited.
    ///
    /// # Arguments
    ///
    /// * `selects` - The kind of the elements that the user selects.
    fn edited(&self, selects: Domain) -> EditedMesh {
        EditedMesh {
            object: self.object,
            selects,
            sees_through: false,
            scale: 1.0,
            details: MeshDetails::default(),
            findings: None,
        }
    }
}

/// How many pixels have a wanted color.
///
/// # Arguments
///
/// * `image` - The pixels.
/// * `is_wanted` - Whether a color is wanted.
fn count(image: &[u8], is_wanted: impl Fn([u8; 3]) -> bool) -> usize {
    let pixels = image.chunks_exact(4);
    pixels.filter(|it| is_wanted([it[0], it[1], it[2]])).count()
}

/// How many pixels have the color of the selection.
///
/// # Arguments
///
/// * `image` - The pixels.
fn green(image: &[u8]) -> usize {
    count(image, |[r, g, b]| g > 150 && r < 100 && b < 150)
}

/// How many pixels have the color of what is not selected.
///
/// # Arguments
///
/// * `image` - The pixels.
fn black(image: &[u8]) -> usize {
    count(image, |color| color.iter().all(|part| *part < 60))
}

/// A cube with something selected.
///
/// # Arguments
///
/// * `selection` - What to select in it.
fn select(selection: impl Fn(&EditMesh) -> Selection) -> EditMesh {
    let mut mesh = cube();
    selection(&mesh).write(&mut mesh);
    mesh
}

/// The corner in front of the camera is selected. No edge has both of its ends
/// selected.
#[test]
fn what_is_selected_stands_out() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, select(|it| Selection::of_vertices(it, |v| v == 7)));
        let without = studio.draw(None);
        let with = studio.draw(Some(studio.edited(Domain::Vertex)));
        assert!(green(&with) > 20, "{}", green(&with));
        assert!(black(&with) > black(&without) + 50);
        let edges = studio.draw(Some(studio.edited(Domain::Edge)));
        assert_eq!(green(&edges), 0);
        assert!(black(&edges) > black(&with));
    }
}

/// The selected corner is on the other side of the cube.
#[test]
fn what_is_behind_is_only_seen_through() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, select(|it| Selection::of_vertices(it, |v| v == 0)));
        let edited = studio.edited(Domain::Vertex);
        let hidden = studio.draw(Some(edited.clone()));
        let through = studio.draw(Some(EditedMesh {
            sees_through: true,
            ..edited
        }));
        assert_eq!(green(&hidden), 0);
        assert!(hidden != through);
    }
}

#[test]
fn edges_with_a_mark_are_seen() {
    let mut mesh = cube();
    mesh.values_mut::<bool>(Domain::Edge, names::SEAM)
        .fill(true);
    let red = |mesh: EditMesh| {
        let mut studio = Studio::new(render_testing::any(), mesh);
        let image = studio.draw(Some(studio.edited(Domain::Edge)));
        count(&image, |[r, g, b]| r > 200 && g < 120 && b < 120)
    };
    assert_eq!(red(cube()), 0);
    assert!(red(mesh) > 200);
}

/// The lines go away from the cube, at the same length whatever the mesh is.
#[test]
fn normals_are_seen() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, cube());
        let edited = studio.edited(Domain::Edge);
        let mut turquoise = |normal_length| {
            let details = MeshDetails {
                face_normals: true,
                normal_length,
                ..MeshDetails::default()
            };
            let image = studio.draw(Some(EditedMesh {
                details,
                ..edited.clone()
            }));
            count(&image, |[r, g, b]| r < 110 && g > 180 && b > 160)
        };
        let [short, long] = [0.2, 0.6].map(&mut turquoise);
        assert!(short > 0 && long > short * 2, "{short} {long}");
    }
}

/// In a mirror, the lines still go away from the surface.
#[test]
fn normals_go_away_from_a_mirrored_mesh() {
    let mut studio = Studio::new(render_testing::any(), cube());
    let mut turquoise = |scale| {
        let world = studio.engine.world_mut();
        world.get_mut::<Transform>(studio.object).unwrap().scale = scale;
        studio.engine.update(Duration::ZERO);
        let image = studio.draw(Some(EditedMesh {
            details: MeshDetails {
                face_normals: true,
                normal_length: 0.6,
                ..MeshDetails::default()
            },
            ..studio.edited(Domain::Edge)
        }));
        count(&image, |[r, g, b]| r < 110 && g > 180 && b > 160)
    };
    let usual = turquoise(Vec3::ONE);
    let mirrored = turquoise(Vec3::new(-1.0, 1.0, 1.0));
    assert!(
        usual > 0 && mirrored.abs_diff(usual) < usual / 4,
        "{usual} {mirrored}"
    );
}

/// Faces and edges have the color of what was found there, and nothing is drawn for a mesh that has other
/// elements since.
#[test]
fn what_is_found_has_a_color() {
    for gpu in render_testing::all() {
        let mut studio = Studio::new(gpu, cube());
        let edited = studio.edited(Domain::Edge);
        let mut red = |domain, count: usize| {
            let findings = Findings {
                domain,
                values: vec![1.0; count],
            };
            let image = studio.draw(Some(EditedMesh {
                findings: Some(Arc::new(findings)),
                ..edited.clone()
            }));
            self::count(&image, |[r, g, b]| {
                r > 140 && r.saturating_sub(g.max(b)) > 50
            })
        };
        let [faces, edges, old] = [(Domain::Face, 6), (Domain::Edge, 12), (Domain::Face, 5)]
            .map(|(domain, count)| red(domain, count));
        assert!(faces > edges * 3 && edges > 200, "{faces} {edges}");
        assert_eq!(old, 0);
    }
}
