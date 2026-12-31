//! Bends meshes with every graphics API of the machine, and checks the pixels.

use animation_types::{Playhead, Timeline};
use engine::Engine;
use engine_api::Assets;
use engine_api::ecs::{ChildOf, Entity, Inactive, Value, World, component_from};
use glam::{Affine3A, Quat, Vec3};
use render::{Gpu, Renderer, ShaderFolder};
use render_api::Pipeline;
use scene_types::{Camera, Hidden, Material, Mesh, MeshInstance, Transform, Vertex};
use skeleton_types::{
    Binding, Bone, Clip, ClipLayer, ClipPlayer, Influence, Influences, Moves, Rest, Skeleton,
    SkeletonBone, Skin, Track, Values,
};
use std::path::Path;
use std::time::Duration;

const SIZE: [u32; 2] = [90, 60];

struct Studio {
    gpu: &'static Gpu,
    engine: Engine,
    renderer: Renderer,
    /// The bone that pulls the mesh.
    bone: Entity,
    mesh: Entity,
}

/// A cube that glows, pulled by one bone, seen from the front.
///
/// # Arguments
///
/// * `gpu` - The graphics card.
fn studio(gpu: &'static Gpu) -> Studio {
    let mut engine = Engine::default();
    let plugins = vec![
        (shader_pass::ENGINE_PLUGIN.create)(),
        (scene::ENGINE_PLUGIN.create)(),
        (light::ENGINE_PLUGIN.create)(),
        (shadow::ENGINE_PLUGIN.create)(),
        (forward::ENGINE_PLUGIN.create)(),
        (skeleton::ENGINE_PLUGIN.create)(),
    ];
    engine.install(plugins).expect("the plugins start");
    add_assets(&mut engine.world().resource_mut::<Assets>().unwrap());

    let world = engine.world_mut();
    let camera = Transform::at(Vec3::Z * 4.0);
    world.spawn((Camera::default(), camera)).unwrap();
    let model = world.spawn(Transform::default()).unwrap();
    let mesh = world.spawn((cube(), skin(), Transform::default(), ChildOf(model)));
    let bone = Bone {
        name: "arm".to_owned(),
    };
    let bone = world.spawn((bone, Transform::default(), ChildOf(model)));
    Studio {
        gpu,
        renderer: renderer(gpu, &engine),
        engine,
        bone: bone.unwrap(),
        mesh: mesh.unwrap(),
    }
}

fn cube() -> MeshInstance {
    MeshInstance {
        mesh: "cube".to_owned(),
        material: "glowing".to_owned(),
    }
}

fn skin() -> Skin {
    Skin {
        skeleton: "arm".to_owned(),
    }
}

/// Adds the mesh, its skeleton, its material and its clip.
///
/// # Arguments
///
/// * `assets` - Where to add them.
fn add_assets(assets: &mut Assets) {
    let mesh = Mesh::cuboid(Vec3::ONE);
    let influences = vec![Influence::new([(0, 1.0)]); mesh.vertices().len()];
    let influences = Influences::new(&mesh, influences).unwrap();
    let bone = SkeletonBone {
        name: "arm".to_owned(),
        from_mesh: Affine3A::IDENTITY,
    };
    let glowing = Material {
        color: Vec3::ZERO,
        emission: Vec3::X,
        ..Material::default()
    };
    let track = Track {
        bone: "arm".to_owned(),
        translation: Values::new(
            vec![0.0, 2.0],
            Moves::Linear(vec![Vec3::X * -2.0, Vec3::X * 2.0]),
        ),
        ..Track::default()
    };
    let clip = Clip {
        seconds: 2.0,
        tracks: vec![track],
    };
    assets.insert("cube", mesh);
    assets.insert("cube", influences);
    assets.insert("arm", Skeleton { bones: vec![bone] });
    assets.insert("glowing", glowing);
    assets.insert("slide", clip);
}

/// What draws the world.
///
/// # Arguments
///
/// * `gpu` - The graphics card.
/// * `engine` - The engine that has the world.
fn renderer(gpu: &Gpu, engine: &Engine) -> Renderer {
    let mut renderer = Renderer::new(&gpu.adapter, gpu.device.clone(), gpu.queue.clone());
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets");
    let text = std::fs::read_to_string(assets.join("pipelines/forward.json")).unwrap();
    let pipeline = Pipeline::from_text(&text).unwrap();
    let shaders = ShaderFolder::new(assets);
    let loaded = renderer.load(pipeline, engine.world(), &shaders, SIZE);
    loaded.expect("the pipeline works");
    renderer
}

impl Studio {
    /// Runs one frame of the engine.
    ///
    /// # Arguments
    ///
    /// * `seconds` - The time that went by.
    fn update(&mut self, seconds: f32) {
        let failures = self.engine.update(Duration::from_secs_f32(seconds));
        assert!(failures.is_empty(), "{failures:?}");
    }

    /// Which thirds of the image have something red: left, middle and right.
    fn seen(&mut self) -> [bool; 3] {
        let pixels = self.pixels();
        let row = (SIZE[1] / 2 * SIZE[0]) as usize;
        [17, 45, 73].map(|x| pixels[(row + x) * 4] > 150)
    }

    /// The image, with four numbers for each pixel.
    fn pixels(&mut self) -> Vec<u8> {
        self.renderer
            .render(self.engine.world(), SIZE)
            .expect("the frame is drawn");
        let image = self.renderer.image().unwrap();
        self.gpu.read(&image.texture).unwrap()
    }

    /// Moves an entity.
    ///
    /// # Arguments
    ///
    /// * `entity` - The entity.
    /// * `place` - Where it goes.
    fn place(&mut self, entity: Entity, place: Transform) {
        *self.engine.world_mut().get_mut(entity).unwrap() = place;
    }
}

const LEFT: [bool; 3] = [true, false, false];
const MIDDLE: [bool; 3] = [false, true, false];
const RIGHT: [bool; 3] = [false, false, true];

/// Runs a test on each graphics card that can bend meshes. The others draw them as they
/// were made.
///
/// # Arguments
///
/// * `test` - The test.
fn with_every_api(test: impl Fn(&mut Studio)) {
    for gpu in render_testing::all() {
        if gpu.device.limits().max_storage_buffers_per_shader_stage >= 4 {
            test(&mut studio(gpu));
        }
    }
}

/// Only the bones place a mesh, wherever its object is. Without its skin, it is where
/// its object is.
#[test]
fn a_mesh_follows_its_bone() {
    with_every_api(|studio| {
        studio.update(0.0);
        assert_eq!(studio.seen(), MIDDLE);
        let bone = studio.bone;
        studio.place(bone, Transform::at(Vec3::X * 2.0));
        studio.update(0.0);
        assert_eq!(studio.seen(), RIGHT);
        let mesh = studio.mesh;
        let turned = Transform {
            rotation: Quat::from_rotation_z(0.7),
            scale: Vec3::splat(3.0),
            ..Transform::at(Vec3::X * -2.0)
        };
        studio.place(mesh, turned);
        studio.update(0.0);
        assert_eq!(studio.seen(), RIGHT);
        studio.engine.world_mut().remove::<Skin>(mesh);
        studio.place(mesh, Transform::at(Vec3::X * -2.0));
        studio.update(0.0);
        assert_eq!(studio.seen(), LEFT);
    });
}

/// All the numbers of a white or of a dark color come through, even those that are not a number for a shader.
#[test]
fn a_mesh_keeps_its_colors() {
    with_every_api(|studio| {
        let cube = Mesh::cuboid(Vec3::ONE);
        let colors = [[255; 4], [255, 0, 0, 255], [1, 0, 128, 255], [0; 4]];
        let vertices = cube.vertices().iter().zip(colors.into_iter().cycle());
        let vertices = vertices.map(|(vertex, color)| Vertex { color, ..*vertex });
        let painted = Mesh::new(vertices.collect(), cube.indices().to_vec()).unwrap();
        {
            let mut assets = studio.engine.world().resource_mut::<Assets>().unwrap();
            assets.insert("cube", painted);
            assets.insert("glowing", Material::default());
        }
        studio.update(0.0);
        let bent = studio.pixels();
        let mesh = studio.mesh;
        studio.engine.world_mut().remove::<Skin>(mesh);
        studio.update(0.0);
        assert_eq!(bent, studio.pixels());
        assert!(bent.chunks(4).any(|pixel| pixel[0] > pixel[1] + 20));
    });
}

/// The same mesh is also there without bones, on the left.
#[test]
fn hidden_and_copied_objects_do_not_mix() {
    with_every_api(|studio| {
        let mesh = studio.mesh;
        let world = studio.engine.world_mut();
        world
            .spawn((cube(), Transform::at(Vec3::X * -2.0)))
            .unwrap();
        studio.update(0.0);
        assert_eq!(studio.seen(), [true, true, false]);
        studio.engine.world_mut().insert(mesh, Hidden).unwrap();
        studio.update(0.0);
        assert_eq!(studio.seen(), LEFT);
    });
}

/// The first frame shows the start. A game that is late does not jump far at once.
#[test]
fn a_game_plays_a_clip() {
    with_every_api(|studio| {
        let model = studio.engine.world().get::<ChildOf>(studio.bone).unwrap().0;
        let player = ClipPlayer {
            clip: "slide".to_owned(),
            ..ClipPlayer::default()
        };
        studio.engine.world_mut().insert(model, player).unwrap();
        studio.update(0.1);
        assert_eq!(studio.seen(), LEFT);
        (0..10).for_each(|_| studio.update(0.1));
        assert_eq!(studio.seen(), MIDDLE);
    });
}

/// The user can move the bone until the moment changes, and that is where it stays
/// without the clip.
#[test]
fn the_editor_shows_the_moment_of_the_playhead() {
    let mut studio = studio(render_testing::any());
    let world = studio.engine.world_mut();
    let model = world.get::<ChildOf>(studio.bone).unwrap().0;
    let player = ClipPlayer {
        clip: "slide".to_owned(),
        is_playing: false,
        ..ClipPlayer::default()
    };
    world.insert(model, player).unwrap();
    let timeline = Timeline::default();
    let last = timeline.start as f32 + timeline.frames_per_second * 1.99;
    world.insert_resource(Playhead(Some(last)));
    studio.update(0.0);
    let x = |studio: &Studio| {
        let place = studio.engine.world().get::<Transform>(studio.bone);
        place.unwrap().translation.x
    };
    assert!((x(&studio) - 1.98).abs() < 1e-3, "{}", x(&studio));
    let bone = studio.bone;
    studio.place(bone, Transform::at(Vec3::X * 7.0));
    studio.update(0.0);
    assert_eq!(x(&studio), 7.0);
    let set_clip = |studio: &mut Studio, clip: &str| {
        let player = studio.engine.world_mut().get_mut::<ClipPlayer>(model);
        player.unwrap().clip = clip.to_owned();
        studio.update(0.0);
    };
    set_clip(&mut studio, "");
    assert_eq!(x(&studio), 7.0);
    set_clip(&mut studio, "slide");
    assert!((x(&studio) - 1.98).abs() < 1e-3);
    set_clip(&mut studio, "");
    assert_eq!(x(&studio), 7.0);
}

/// The layer only moves the hand, halfway. The next clip then leaves the arm, which goes back
/// little by little.
///
/// Nothing moves the hand once its layer is gone.
#[test]
fn clips_are_mixed_and_leave_bones_at_rest() {
    let mut studio = studio(render_testing::any());
    let arm = studio.bone;
    let world = studio.engine.world_mut();
    let model = world.get::<ChildOf>(arm).unwrap().0;
    let hand = Bone {
        name: "hand".to_owned(),
    };
    let hand = world.spawn((hand, Transform::at(Vec3::Y), ChildOf(arm)));
    let hand = hand.unwrap();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert("arm up", raise("arm"));
    assets.insert("all up", {
        let tracks = ["arm", "hand"].map(|bone| raise(bone).tracks);
        Clip {
            seconds: 1.0,
            tracks: tracks.concat(),
        }
    });
    drop(assets);
    let layer = ClipLayer {
        clip: "all up".to_owned(),
        below: "hand".to_owned(),
        weight: 0.5,
        ..ClipLayer::default()
    };
    let player = ClipPlayer {
        clip: "arm up".to_owned(),
        layers: vec![layer],
        ..ClipPlayer::default()
    };
    world.insert(model, player).unwrap();
    let y = |studio: &Studio, bone: Entity| {
        let place = studio.engine.world().get::<Transform>(bone);
        place.unwrap().translation.y
    };
    (0..3).for_each(|_| studio.update(0.1));
    assert_eq!([y(&studio, arm), y(&studio, hand)], [3.0, 2.0]);

    let mut player = studio.engine.world_mut().get_mut::<ClipPlayer>(model);
    let player = player.as_mut().unwrap();
    player.clip = "slide".to_owned();
    player.layers.clear();
    let mut heights = Vec::new();
    for _ in 0..4 {
        studio.update(0.1);
        heights.push(y(&studio, arm));
    }
    assert!((heights[1] - 1.5).abs() < 1e-3, "{heights:?}");
    assert_eq!([heights[0], heights[2], heights[3]], [3.0, 0.0, 0.0]);
    assert_eq!(y(&studio, hand), 1.0);
    assert!(!studio.engine.world().has::<Rest>(hand));
}

/// A rider stays as it is while the horse under it goes on.
#[test]
fn a_player_that_waits_keeps_its_bones_under_another_one() {
    let mut studio = studio(render_testing::any());
    let world = studio.engine.world_mut();
    let model = world.get::<ChildOf>(studio.bone).unwrap().0;
    let horse = world.spawn((Transform::default(), ClipPlayer::default()));
    world.insert(model, ChildOf(horse.unwrap())).unwrap();
    let mut rider = ClipPlayer {
        clip: "slide".to_owned(),
        fade: 0.0,
        ..ClipPlayer::default()
    };
    world.insert(model, rider.clone()).unwrap();
    (0..4).for_each(|_| studio.update(0.5));
    let place = |studio: &Studio| {
        let place = studio.engine.world().get::<Transform>(studio.bone);
        place.unwrap().translation
    };
    let before = place(&studio);
    assert_ne!(before, Vec3::ZERO);

    let world = studio.engine.world_mut();
    rider.is_playing = false;
    world.insert(model, rider).unwrap();
    studio.update(0.5);
    studio.update(0.5);
    assert_eq!(place(&studio), before);
}

/// Without a player to hold them, bones are where they were before it.
#[test]
fn bones_go_back_to_rest_without_their_player() {
    let leave: [fn(&mut World, Entity); 2] = [
        |world, model| drop(world.remove::<ClipPlayer>(model)),
        |world, model| assert!(world.set_enabled::<ClipPlayer>(model, false)),
    ];
    for leave in leave {
        let mut studio = studio(render_testing::any());
        let model = studio.engine.world().get::<ChildOf>(studio.bone).unwrap().0;
        let player = ClipPlayer {
            clip: "slide".to_owned(),
            fade: 0.0,
            ..ClipPlayer::default()
        };
        let world = studio.engine.world_mut();
        world.insert(model, player).unwrap();
        studio.update(0.5);
        let place = |studio: &Studio| {
            let place = studio.engine.world().get::<Transform>(studio.bone);
            place.unwrap().translation
        };
        let shown = place(&studio);
        assert_ne!(shown, Vec3::ZERO);

        studio.engine.world_mut().insert(model, Inactive).unwrap();
        studio.update(0.5);
        studio.engine.world_mut().remove::<Inactive>(model);
        assert_eq!(place(&studio), shown, "what is put aside does not move");

        leave(studio.engine.world_mut(), model);
        studio.update(0.5);
        assert_eq!(place(&studio), Vec3::ZERO);
        assert!(!studio.engine.world().has::<Rest>(studio.bone));
    }
}

/// Holds a bone 3 meters above its parent.
///
/// # Arguments
///
/// * `bone` - The name of the bone.
fn raise(bone: &str) -> Clip {
    let track = Track {
        bone: bone.to_owned(),
        translation: Values::new(vec![0.0], Moves::Step(vec![Vec3::Y * 3.0])),
        ..Track::default()
    };
    Clip {
        seconds: 1.0,
        tracks: vec![track],
    }
}

/// The bones of a file saved before they had all their fields.
#[test]
fn a_binding_with_missing_fields_is_read() {
    let saved: Value = r#"{ "bones": [{ "name": "hip" }] }"#.parse().unwrap();
    let binding = component_from::<Binding>(saved).unwrap();
    assert_eq!(binding.bones[0].name, "hip");
    assert_eq!(binding.bones[0].from_mesh, Affine3A::IDENTITY);
}
