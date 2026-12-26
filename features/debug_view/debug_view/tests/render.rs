//! Looks at a scene in every way, with every graphics API of the machine.

use engine::Engine;
use engine_api::Assets;
use glam::{Affine3A, Vec3};
use render::{Gpu, Renderer, ShaderFolder};
use render_api::{Lens, Pipeline, Viewpoint};
use scene_types::{Camera, Material, Mesh, MeshInstance, Transform, Transparency};
use std::f32::consts::PI;
use std::time::Duration;

const SIZE: [u32; 2] = [200, 200];

/// The image of a red cube in the dark. The eye is in front of a face of 60 pixels, at 4
/// meters from it.
///
/// # Arguments
///
/// * `gpu` - The card to draw with.
/// * `pipeline` - Text of the pipeline.
fn draw(gpu: &Gpu, pipeline: &str) -> Image {
    draw_from(gpu, pipeline, None)
}

/// The same scene, from another place.
///
/// # Arguments
///
/// * `gpu` - The card to draw with.
/// * `pipeline` - Text of the pipeline.
/// * `viewpoint` - Where to look from, instead of the camera.
fn draw_from(gpu: &Gpu, pipeline: &str, viewpoint: Option<Viewpoint>) -> Image {
    let pipeline = Pipeline::from_text(pipeline).expect("the pipeline is valid");
    draw_pipeline(gpu, pipeline, viewpoint)
}

/// The same scene, with a pipeline that was changed.
///
/// # Arguments
///
/// * `gpu` - The card to draw with.
/// * `pipeline` - The pipeline.
/// * `viewpoint` - Where to look from, instead of the camera.
fn draw_pipeline(gpu: &Gpu, pipeline: Pipeline, viewpoint: Option<Viewpoint>) -> Image {
    let red = Material {
        color: Vec3::X,
        ..Material::default()
    };
    draw_material(gpu, pipeline, viewpoint, red)
}

/// The same scene, with a cube of another material.
///
/// # Arguments
///
/// * `gpu` - The card to draw with.
/// * `pipeline` - The pipeline.
/// * `viewpoint` - Where to look from, instead of the camera.
/// * `material` - The material of the cube.
fn draw_material(
    gpu: &Gpu,
    pipeline: Pipeline,
    viewpoint: Option<Viewpoint>,
    material: Material,
) -> Image {
    let mut engine = Engine::default();
    let plugins = [
        &scene::ENGINE_PLUGIN,
        &overlay::ENGINE_PLUGIN,
        &debug_view::ENGINE_PLUGIN,
    ];
    let plugins = plugins.map(|plugin| (plugin.create)()).into();
    engine.install(plugins).expect("the plugins start");
    let mut assets = engine.world().resource_mut::<Assets>().unwrap();
    assets.insert("cube", Mesh::cuboid(Vec3::ONE));
    assets.insert("cube", material);
    drop(assets);

    let world = engine.world_mut();
    let camera = Camera {
        field_of_view: 2.0 * (100.0_f32 / 60.0 / 4.0).atan(),
        ..Camera::default()
    };
    let cube = MeshInstance {
        mesh: "cube".to_owned(),
        material: "cube".to_owned(),
    };
    let place = Transform::at(Vec3::Z * 4.5);
    world.spawn((camera, place)).expect("the world has room");
    let place = Transform::at(Vec3::ZERO);
    world.spawn((cube, place)).expect("the world has room");
    let failures = engine.update(Duration::ZERO);
    assert!(failures.is_empty(), "{failures:?}");

    let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
    let loaded = renderer.load(pipeline, engine.world(), &ShaderFolder::new("."), SIZE);
    loaded.expect("the pipeline works");
    renderer.viewpoint = viewpoint;
    let result = renderer.render(engine.world(), SIZE);
    result.expect("the frame is drawn");
    let image = renderer.image().expect("an image was drawn");
    Image(gpu.read(&image.texture).expect("the pixels are read"))
}

struct Image(Vec<u8>);

impl Image {
    /// Color of a pixel.
    ///
    /// # Arguments
    ///
    /// * `x` - Column, from the left.
    /// * `y` - Row, from the top.
    fn at(&self, [x, y]: [u32; 2]) -> [u8; 3] {
        let start = (y * SIZE[0] + x) as usize * 4;
        self.0[start..start + 3].try_into().unwrap()
    }
}

const CORNER: [u32; 2] = [10, 10];
const FACE: [u32; 2] = [90, 120];

#[test]
fn materials_are_seen_without_lights() {
    for gpu in render_testing::all() {
        let image = draw(gpu, include_str!("../../debug_view_editor/src/unlit.json"));
        assert_eq!(image.at(FACE), [255, 0, 0]);
        assert_eq!(image.at(CORNER), [0; 3]);
    }
}

#[test]
fn a_surface_that_faces_the_eye_has_a_blue_normal() {
    for gpu in render_testing::all() {
        let normals = include_str!("../../debug_view_editor/src/normals.json");
        let [red, green, blue] = draw(gpu, normals).at(FACE);
        assert!(red.abs_diff(128) <= 1 && green.abs_diff(128) <= 1);
        assert_eq!(blue, 255);
    }
}

/// Half of the light is lost every 10 meters.
#[test]
fn what_is_close_is_bright() {
    for gpu in render_testing::all() {
        let image = draw(gpu, include_str!("../../debug_view_editor/src/depth.json"));
        let expected = 255.0 * 0.5_f32.powf(0.4);
        let [light, ..] = image.at([100, 100]);
        assert!((f32::from(light) - expected).abs() <= 2.0, "{light}");
        assert_eq!(image.at(CORNER), [0; 3]);
    }
}

/// The front face is at 4 meters, then behind the eye.
#[test]
fn a_plan_has_a_depth_too() {
    for (distance, expected) in [(4.5, 255.0 * 0.5_f32.powf(0.4)), (0.0, 255.0)] {
        let viewpoint = Viewpoint {
            place: Affine3A::from_translation(Vec3::Z * distance),
            lens: Lens::Orthographic {
                height: 2.0,
                far: 1000.0,
            },
            near: -1000.0,
        };
        for gpu in render_testing::all() {
            let depth = include_str!("../../debug_view_editor/src/depth.json");
            let [light, ..] = draw_from(gpu, depth, Some(viewpoint)).at([100, 100]);
            assert!((f32::from(light) - expected).abs() <= 2.0, "{light}");
        }
    }
}

/// The lines are the left, the diagonal and the right, of the front face and of the
/// back one.
#[test]
fn only_the_sides_of_triangles_are_drawn() {
    for gpu in render_testing::all() {
        let wireframe = include_str!("../../debug_view_editor/src/wireframe.json");
        let image = draw(gpu, wireframe);
        let empty = image.at(CORNER);
        let row = |y| (0..SIZE[0]).filter(move |x| image.at([*x, y]) != empty);
        let lines: Vec<_> = row(115).collect();
        assert!((5..=8).contains(&lines.len()), "{lines:?}");
        assert!(lines[0].abs_diff(70) <= 1, "{lines:?}");
        assert!(lines[lines.len() - 1].abs_diff(130) <= 1, "{lines:?}");
    }
}

const SOLID: &str = include_str!("../../debug_view_editor/src/solid.json");

/// The red cube is gray, and lighter from the top than from the bottom.
#[test]
fn a_solid_shape_has_no_color() {
    for gpu in render_testing::all() {
        let image = draw(gpu, SOLID);
        let [red, green, blue] = image.at(FACE);
        assert!(red.abs_diff(green) <= 6 && green.abs_diff(blue) <= 6);
        assert!(red > 100 && red < 255, "{red}");
    }
}

/// The lights of the solid shapes turn with the eye, not those of the materials.
#[test]
fn a_solid_shape_is_lit_from_the_eye() {
    let preview = include_str!("../../debug_view_editor/src/material_preview.json");
    let behind = Viewpoint {
        place: Affine3A::from_rotation_y(PI) * Affine3A::from_translation(Vec3::Z * 4.5),
        lens: Lens::Perspective { field_of_view: 0.8 },
        near: 0.1,
    };
    let front = Viewpoint {
        place: Affine3A::from_translation(Vec3::Z * 4.5),
        ..behind
    };
    for gpu in render_testing::all() {
        let [solid, preview] = [SOLID, preview].map(|pipeline| {
            [front, behind].map(|it| draw_from(gpu, pipeline, Some(it)).at([100, 100])[0])
        });
        assert!(solid[0].abs_diff(solid[1]) <= 1, "{solid:?}");
        assert!(preview[0] > preview[1] + 20, "{preview:?}");
    }
}

#[test]
fn a_preview_shows_the_colors_of_the_materials() {
    for gpu in render_testing::all() {
        let preview = include_str!("../../debug_view_editor/src/material_preview.json");
        let [red, green, blue] = draw(gpu, preview).at(FACE);
        assert!(red > 150, "{red}");
        assert!(green < red / 2 && blue < red / 2, "{green} {blue}");
    }
}

/// Glass only shows what is behind it in the preview. The solid shapes ignore it, like every material.
#[test]
fn a_preview_sees_through_glass() {
    let glass = |opacity| Material {
        color: Vec3::X,
        opacity,
        transparency: Transparency::Blended,
        ..Material::default()
    };
    let preview = include_str!("../../debug_view_editor/src/material_preview.json");
    for gpu in render_testing::all() {
        let draw = |pipeline, opacity| {
            let pipeline = Pipeline::from_text(pipeline).unwrap();
            draw_material(gpu, pipeline, None, glass(opacity))
        };
        let [full, thin, none] = [1.0, 0.3, 0.0].map(|it| draw(preview, it).at(FACE)[0]);
        assert!(full > thin + 30 && thin > none + 30, "{full} {thin} {none}");
        let image = draw(preview, 0.0);
        assert_eq!(image.at(FACE), image.at(CORNER));
        assert_eq!(draw(SOLID, 0.3).at(FACE), draw(SOLID, 1.0).at(FACE));
    }
}

/// The left, the diagonal and the right of the front face are over it. The back face is hidden.
#[test]
fn wires_are_drawn_where_no_surface_hides_them() {
    let solid = || Pipeline::from_text(SOLID).unwrap();
    let wires = include_str!("../../debug_view_editor/src/wires.json");
    let mut wired = solid();
    let added = wired.add_overlay("wires", &Pipeline::from_text(wires).unwrap());
    added.expect("the overlay only reads the image");
    for gpu in render_testing::all() {
        let [before, after] = [solid(), wired.clone()].map(|it| draw_pipeline(gpu, it, None));
        let changed = |x: &u32| before.at([*x, 115]) != after.at([*x, 115]);
        let lines: Vec<_> = (0..SIZE[0]).filter(changed).collect();
        assert!((2..=4).contains(&lines.len()), "{lines:?}");
        assert!(lines[lines.len() - 1].abs_diff(130) <= 1, "{lines:?}");
    }
}
