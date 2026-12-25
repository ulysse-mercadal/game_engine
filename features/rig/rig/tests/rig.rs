use edit_mesh_types::{EditMesh, EditableMesh, StoredMesh};
use engine::Engine;
use engine_api::ecs::{ChildOf, Entity, World};
use engine_api::{Assets, Command, CommandError, Tasks};
use glam::{Affine3A, Quat, Vec3};
use rig_types::{AttachToBones, DetachFromBones, KeepPose};
use scene_types::{DrawnMeshes, GlobalTransform, Mesh, MeshInstance, Transform};
use skeleton_types::{
    Binding, Bone, Influence, Influences, Skeleton, SkeletonBone, Skin, find_around,
};
use std::time::Duration;

/// A post of 2 meters around two bones that go up from the ground.
struct Fixture {
    engine: Engine,
    post: Entity,
    low: Entity,
    high: Entity,
}

impl Fixture {
    fn new() -> Self {
        let mut engine = Engine::default();
        let entries = [
            &scene::ENGINE_PLUGIN,
            &skeleton::ENGINE_PLUGIN,
            &modeling::ENGINE_PLUGIN,
            &rig::ENGINE_PLUGIN,
        ];
        let plugins = entries.iter().map(|entry| (entry.create)()).collect();
        engine.install(plugins).unwrap();
        let mut assets = engine.world().resource_mut::<Assets>().unwrap();
        assets.insert("post", Mesh::cuboid(Vec3::new(0.2, 2.0, 0.2)));
        drop(assets);
        let world = engine.world_mut();
        let bone = |name: &str| Bone {
            name: name.to_owned(),
        };
        let low = world.spawn((bone("low"), Transform::default())).unwrap();
        let high = (bone("high"), Transform::at(Vec3::Y), ChildOf(low));
        let high = world.spawn(high).unwrap();
        let mesh = MeshInstance {
            mesh: "post".to_owned(),
            ..MeshInstance::default()
        };
        let post = world.spawn((mesh, Transform::at(Vec3::Y))).unwrap();
        let mut fixture = Self {
            engine,
            post,
            low,
            high,
        };
        fixture.update();
        fixture
    }

    fn update(&mut self) {
        for _ in 0..4 {
            let failures = self.engine.update(Duration::ZERO);
            assert!(failures.is_empty(), "{failures:?}");
            self.engine.world().resource::<Tasks>().unwrap().wait();
        }
    }

    /// Makes a change, and returns what undoes it.
    ///
    /// # Arguments
    ///
    /// * `command` - the change
    fn run(&mut self, command: impl Command + 'static) -> Result<Box<dyn Command>, CommandError> {
        let undo = Box::new(command).apply(self.engine.world_mut());
        self.update();
        undo
    }

    fn attach(&mut self) -> Box<dyn Command> {
        let command = AttachToBones {
            object: self.post,
            bone: self.high,
        };
        self.run(command).unwrap()
    }

    fn world(&self) -> &World {
        self.engine.world()
    }

    /// The corners around what is drawn, in the world. `None` if no bone pulls it.
    fn bounds(&self) -> Option<[Vec3; 2]> {
        let world = self.world();
        let drawn = world.get::<DrawnMeshes>(self.post)?;
        let assets = world.resource::<Assets>()?;
        let name = &drawn.0[0].mesh;
        let (mesh, influences) = (assets.get::<Mesh>(name)?, assets.get::<Influences>(name)?);
        let (skin, binding) = (world.get::<Skin>(self.post)?, world.get(self.post));
        let skeleton = Skeleton::of(&assets, &skin, binding.as_deref(), influences)?;
        let names = skeleton.bones.iter().map(|bone| bone.name.as_str());
        let bones = find_around(world, self.post, names);
        let place = |entity| Some(world.get::<GlobalTransform>(entity)?.affine);
        let places = bones.into_iter().map(|bone| place(bone?));
        let post = place(self.post)?;
        let bent = influences.bend(mesh, &skeleton.moves(&post, places)?)?;
        let points = bent.vertices().iter();
        let points = points.map(|it| post.transform_point3(it.position.into()));
        let corners = points.map(|point| [point, point]);
        corners.reduce(|[low, high], [point, _]| [low.min(point), high.max(point)])
    }

    fn stored(&self) -> EditMesh {
        let path = &self.world().get::<EditableMesh>(self.post).unwrap().path;
        let assets = self.world().resource::<Assets>().unwrap();
        EditMesh::clone(&assets.get::<StoredMesh>(path).unwrap().0)
    }
}

/// Whether a box is where it must be.
///
/// # Arguments
///
/// * `bounds` - its lowest and highest corners
/// * `expected` - where they must be
fn is_close(bounds: Option<[Vec3; 2]>, expected: [[f32; 3]; 2]) -> bool {
    let bounds = bounds.expect("bones pull the mesh");
    let expected = expected.map(Vec3::from);
    let mut pairs = bounds.iter().zip(&expected);
    pairs.all(|(a, b)| a.abs_diff_eq(*b, 0.02))
}

const UP: [[f32; 3]; 2] = [[-0.1, 0.0, -0.1], [0.1, 2.0, 0.1]];

#[test]
fn an_attached_mesh_follows_the_bones() {
    let mut fixture = Fixture::new();
    fixture.attach();
    assert!(is_close(fixture.bounds(), UP), "{:?}", fixture.bounds());
    let turn = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2);
    let bone = Transform {
        rotation: turn,
        ..Transform::at(Vec3::Y)
    };
    let (high, low) = (fixture.high, fixture.low);
    fixture.engine.world_mut().insert(high, bone).unwrap();
    fixture.update();
    let [lowest, highest] = fixture.bounds().unwrap();
    assert!((highest.x - 1.0).abs() < 0.15, "{highest}");
    assert!(lowest.y.abs() < 0.1, "{lowest}");

    let moved = Transform::at(Vec3::X * 5.0);
    fixture.engine.world_mut().insert(low, moved).unwrap();
    fixture.update();
    assert!(fixture.bounds().unwrap()[0].x > 4.8);
}

#[test]
fn attaching_can_be_undone() {
    let mut fixture = Fixture::new();
    let undo = fixture.attach();
    let redo = undo.apply(fixture.engine.world_mut()).unwrap();
    fixture.update();
    let world = fixture.world();
    assert!(world.has::<MeshInstance>(fixture.post));
    assert!(!world.has::<Skin>(fixture.post) && !world.has::<ChildOf>(fixture.post));
    redo.apply(fixture.engine.world_mut()).unwrap();
    fixture.update();
    assert!(is_close(fixture.bounds(), UP));
}

#[test]
fn a_mesh_can_keep_a_new_pose_or_be_detached() {
    let mut fixture = Fixture::new();
    fixture.attach();
    let low = fixture.low;
    let moved = Transform::at(Vec3::X * 3.0);
    fixture.engine.world_mut().insert(low, moved).unwrap();
    fixture.update();
    let place = fixture
        .world()
        .get::<GlobalTransform>(fixture.post)
        .unwrap()
        .affine;
    fixture.run(KeepPose(fixture.post)).unwrap();
    let x = place.translation.x;
    let expected = UP.map(|[a, b, c]| [a + x, b, c]);
    assert!(is_close(fixture.bounds(), expected));
    fixture.run(DetachFromBones(fixture.post)).unwrap();
    assert!(!fixture.world().has::<Binding>(fixture.post));
    assert_eq!(fixture.stored().weights().groups(), ["low", "high"]);
    assert!(fixture.run(DetachFromBones(fixture.post)).is_err());
    assert!(fixture.run(KeepPose(fixture.post)).is_err());
}

#[test]
fn two_bones_with_the_same_name_are_refused() {
    let mut fixture = Fixture::new();
    let same = Bone {
        name: "low".to_owned(),
    };
    let high = fixture.high;
    fixture.engine.world_mut().insert(high, same).unwrap();
    let command = AttachToBones {
        object: fixture.post,
        bone: high,
    };
    let error = fixture.run(command).err().unwrap();
    assert!(error.to_string().contains("low"));
    assert!(fixture.world().has::<MeshInstance>(fixture.post));
}

#[test]
fn a_mesh_of_a_file_keeps_its_bones_once_editable() {
    let mut fixture = Fixture::new();
    let post = fixture.post;
    let mut assets = fixture.world().resource_mut::<Assets>().unwrap();
    let bones = ["high", "low"].map(|name| SkeletonBone {
        name: name.to_owned(),
        from_mesh: Affine3A::IDENTITY,
    });
    let bones = bones.to_vec();
    assets.insert("post", Skeleton { bones });
    let mesh = assets.get::<Mesh>("post").unwrap().clone();
    let pulls = mesh.vertices().iter().map(|vertex| {
        let bone = if vertex.position[1] > 0.0 { 0 } else { 1 };
        Influence::new([(bone, 1.0)])
    });
    let influences = Influences::new(&mesh, pulls.collect()).unwrap();
    assets.insert("post", influences);
    drop(assets);
    let skin = Skin {
        skeleton: "post".to_owned(),
    };
    fixture.engine.world_mut().insert(post, skin).unwrap();
    fixture.run(modeling_types::MakeEditable(post)).unwrap();
    let mesh = fixture.stored();
    assert_eq!(mesh.weights().groups(), ["high", "low"]);
    assert_eq!(mesh.positions().len(), 8);
    for (vertex, position) in mesh.positions().iter().enumerate() {
        let group = if position.y > 0.0 { 0 } else { 1 };
        assert_eq!(mesh.weights().value(vertex as u32, group), 1.0);
    }
    assert!(fixture.bounds().is_some());
}
