use edit_mesh_types::{EditMesh, EditableMesh, ReplaceMesh, StoredMesh, Weight, Weights};
use engine::Engine;
use engine_api::ecs::{ChildOf, Entity, World};
use engine_api::{Assets, Command, CommandError, Tasks};
use glam::{Affine3A, Quat, Vec3};
use modeling_types::SculptObject;
use rig_types::{AttachToBones, DetachFromBones, KeepPose, RemoveBone};
use scene_types::{DrawnMeshes, GlobalTransform, Mesh, MeshInstance, Previewed, Transform};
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
    /// * `command` - The change.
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
        let drawn = world.get::<DrawnMeshes>(self.post);
        let assets = world.resource::<Assets>()?;
        let name = match &drawn {
            Some(drawn) => drawn.0[0].mesh.clone(),
            None => world.get::<MeshInstance>(self.post)?.mesh.clone(),
        };
        let name = &name;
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

    /// Moves the skeleton 5 meters along X.
    fn move_low(&mut self) {
        let moved = Transform::at(Vec3::X * 5.0);
        self.engine.world_mut().insert(self.low, moved).unwrap();
        self.update();
    }

    fn path(&self) -> String {
        let mesh = self.world().get::<EditableMesh>(self.post);
        mesh.unwrap().path.clone()
    }

    fn stored(&self) -> EditMesh {
        let path = self.path();
        let assets = self.world().resource::<Assets>().unwrap();
        EditMesh::clone(&assets.get::<StoredMesh>(&path).unwrap().0)
    }
}

/// Whether a box is where it must be.
///
/// # Arguments
///
/// * `bounds` - Its lowest and highest corners.
/// * `expected` - Where they must be.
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

/// A vertex has to be drawn where the user sculpts it.
#[test]
fn bones_leave_a_mesh_that_is_sculpted() {
    let mut fixture = Fixture::new();
    fixture.attach();
    fixture.move_low();
    assert!(fixture.bounds().is_some());
    let undo = fixture.run(SculptObject(Some(fixture.post))).unwrap();
    assert!(fixture.bounds().is_none());
    undo.apply(fixture.engine.world_mut()).unwrap();
    fixture.update();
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
    assert_eq!(error.to_string(), "several bones have the same name");
    assert!(fixture.world().has::<MeshInstance>(fixture.post));
}

/// The post, as if it came from a file with its bones: `high` holds the top, and `low` the rest.
fn post_of_a_file() -> Fixture {
    let mut fixture = Fixture::new();
    let post = fixture.post;
    let mut assets = fixture.world().resource_mut::<Assets>().unwrap();
    let bones = [("high", Vec3::ZERO), ("low", Vec3::Y)].map(|(name, place)| SkeletonBone {
        name: name.to_owned(),
        from_mesh: Affine3A::from_translation(place),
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
    let world = fixture.engine.world_mut();
    let model = world.spawn(Transform::default()).unwrap();
    world.insert(fixture.low, ChildOf(model)).unwrap();
    world.insert(post, ChildOf(model)).unwrap();
    world.insert(post, skin).unwrap();
    fixture.update();
    fixture
}

#[test]
fn a_bone_removed_from_a_file_gives_its_vertices_to_the_one_before() {
    let mut fixture = post_of_a_file();
    let undo = fixture.run(RemoveBone(fixture.high)).unwrap();
    fixture.move_low();
    assert!(is_close(fixture.bounds(), moved_box()));

    let make_editable = modeling_types::MakeEditable(fixture.post);
    let make_file = fixture.run(make_editable).unwrap();
    assert_eq!(fixture.stored().weights().groups(), ["low"]);
    assert!(is_close(fixture.bounds(), moved_box()));

    make_file.apply(fixture.engine.world_mut()).unwrap();
    undo.apply(fixture.engine.world_mut()).unwrap();
    fixture.update();
    assert!(!fixture.world().has::<Binding>(fixture.post));
    assert!(is_close(fixture.bounds(), moved_box()));
}

#[test]
fn a_mesh_of_a_file_keeps_its_bones_once_editable() {
    let mut fixture = post_of_a_file();
    let post = fixture.post;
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

/// The box of [`UP`] once everything moved 5 meters along X.
fn moved_box() -> [[f32; 3]; 2] {
    UP.map(|[x, y, z]| [x + 5.0, y, z])
}

#[test]
fn a_removed_bone_gives_its_mesh_to_the_one_before() {
    let mut fixture = Fixture::new();
    fixture.attach();
    let undo = fixture.run(RemoveBone(fixture.high)).unwrap();
    assert_eq!(fixture.stored().weights().groups(), ["low"]);
    fixture.move_low();
    assert!(is_close(fixture.bounds(), moved_box()));
    undo.apply(fixture.engine.world_mut()).unwrap();
    fixture.update();
    assert_eq!(fixture.stored().weights().groups(), ["low", "high"]);
    assert!(is_close(fixture.bounds(), moved_box()));
}

#[test]
fn groups_that_are_not_bones_hold_nothing() {
    let mut fixture = Fixture::new();
    fixture.attach();
    let mut mesh = fixture.stored();
    let old = mesh.weights().clone();
    let groups = ["low", "high", "wind"].map(str::to_owned).to_vec();
    let vertices = (0..mesh.positions().len() as u32).map(|vertex| {
        let wind = Weight {
            group: 2,
            value: 1.0,
        };
        old.of(vertex).iter().copied().chain([wind]).collect()
    });
    let weights = Weights::new(groups, vertices.collect()).unwrap();
    mesh.set_weights(weights).unwrap();
    let path = fixture.path();
    fixture.run(ReplaceMesh::new(path, mesh)).unwrap();
    fixture.move_low();
    assert!(is_close(fixture.bounds(), moved_box()));
}

/// Attaching it once more, without detaching it first, computes them again.
#[test]
fn painted_weights_stay_for_the_next_time() {
    let mut fixture = Fixture::new();
    fixture.attach();
    let mut mesh = fixture.stored();
    let groups = ["low", "high"].map(str::to_owned).to_vec();
    let pulls = [(0, 0.25), (1, 0.75)].map(|(group, value)| Weight { group, value });
    let vertices = vec![pulls.to_vec(); mesh.positions().len()];
    let painted = Weights::new(groups, vertices).unwrap();
    mesh.set_weights(painted.clone()).unwrap();
    let path = fixture.path();
    fixture.run(ReplaceMesh::new(path, mesh)).unwrap();
    fixture.run(DetachFromBones(fixture.post)).unwrap();
    fixture.attach();
    assert_eq!(fixture.stored().weights(), &painted);
    assert!(fixture.world().has::<Binding>(fixture.post));
    fixture.move_low();
    assert!(is_close(fixture.bounds(), moved_box()));
    fixture.attach();
    assert_ne!(fixture.stored().weights(), &painted);
}

/// The weights that stayed say nothing about it.
#[test]
fn a_bone_added_while_the_mesh_is_detached_pulls_it() {
    let mut fixture = Fixture::new();
    fixture.attach();
    fixture.run(DetachFromBones(fixture.post)).unwrap();
    let end = Bone {
        name: "end".to_owned(),
    };
    let end = (end, Transform::at(Vec3::Y), ChildOf(fixture.high));
    fixture.engine.world_mut().spawn(end).unwrap();
    fixture.update();
    fixture.attach();
    let mesh = fixture.stored();
    let weights = mesh.weights();
    assert_eq!(weights.groups(), ["low", "high", "end"]);
    let mut vertices = 0..mesh.positions().len() as u32;
    assert!(vertices.any(|vertex| weights.value(vertex, 2) > 0.0));
}

/// The post of a file whose skeleton has two bones that no vertex follows, once it can be edited.
fn post_with_unused_bones() -> Fixture {
    let mut fixture = post_of_a_file();
    let root = Bone {
        name: "root".to_owned(),
    };
    let jaw = Bone {
        name: "jaw".to_owned(),
    };
    let model = fixture.world().get::<ChildOf>(fixture.low).unwrap().0;
    let high = fixture.high;
    let world = fixture.engine.world_mut();
    world.insert(model, root).unwrap();
    let jaw = (jaw, Transform::at(Vec3::Y), ChildOf(high));
    world.spawn(jaw).unwrap();
    fixture.update();
    let make_editable = modeling_types::MakeEditable(fixture.post);
    fixture.run(make_editable).unwrap();
    fixture
}

/// The weights of the groups with these names, for every vertex.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `names` - The groups, which must be there.
fn pulls(mesh: &EditMesh, names: [&str; 2]) -> Vec<[f32; 2]> {
    let weights = mesh.weights();
    let groups = names.map(|name| weights.group(name).expect("the group is there"));
    let vertices = 0..mesh.positions().len() as u32;
    let pulls = vertices.map(|vertex| groups.map(|group| weights.value(vertex, group)));
    pulls.collect()
}

/// Not every bone of the skeleton of a file pulls each one of its meshes.
#[test]
fn a_mesh_of_a_file_keeps_its_weights_for_the_next_time() {
    let mut fixture = post_with_unused_bones();
    let before = fixture.stored();
    let undo = fixture.run(DetachFromBones(fixture.post)).unwrap();
    undo.apply(fixture.engine.world_mut()).unwrap();
    fixture.update();
    assert_eq!(fixture.stored().weights(), before.weights());
    fixture.run(KeepPose(fixture.post)).unwrap();
    fixture.run(DetachFromBones(fixture.post)).unwrap();
    fixture.attach();
    let names = ["low", "high"];
    assert_eq!(pulls(&fixture.stored(), names), pulls(&before, names));
    fixture.move_low();
    assert!(fixture.bounds().is_some());
}

/// A bone that is added once the mesh of a file is detached is a new one.
#[test]
fn a_bone_added_while_the_mesh_of_a_file_is_detached_changes_its_weights() {
    let mut fixture = post_with_unused_bones();
    fixture.run(DetachFromBones(fixture.post)).unwrap();
    let end = Bone {
        name: "end".to_owned(),
    };
    let end = (end, Transform::at(Vec3::Y * 0.5), ChildOf(fixture.high));
    fixture.engine.world_mut().spawn(end).unwrap();
    fixture.update();
    let before = fixture.stored();
    assert!(before.weights().group("end").is_none());
    fixture.attach();
    let after = fixture.stored();
    assert!(after.weights().group("end").is_some());
    let names = ["low", "high"];
    assert_ne!(pulls(&after, names), pulls(&before, names));
}

/// The bones that the mesh had when it was attached are the only ones that it knows.
#[test]
fn a_bone_added_to_an_attached_mesh_pulls_it_once_it_is_attached_again() {
    let mut fixture = Fixture::new();
    fixture.attach();
    let end = Bone {
        name: "end".to_owned(),
    };
    let end = (end, Transform::at(Vec3::Y), ChildOf(fixture.high));
    fixture.engine.world_mut().spawn(end).unwrap();
    fixture.update();
    fixture.run(DetachFromBones(fixture.post)).unwrap();
    assert_eq!(fixture.stored().weights().groups(), ["low", "high"]);
    fixture.attach();
    let pulls = pulls(&fixture.stored(), ["low", "end"]);
    assert!(pulls.iter().any(|[_, end]| *end > 0.0), "{pulls:?}");
}

#[test]
fn an_object_that_shares_its_mesh_gets_its_own() {
    let mut fixture = Fixture::new();
    fixture.attach();
    let (path, before) = (fixture.path(), fixture.stored());
    let same = EditableMesh { path: path.clone() };
    let twin = (same, Transform::at(Vec3::Y * 0.2));
    let twin = fixture.engine.world_mut().spawn(twin).unwrap();
    fixture.update();
    let attach = AttachToBones {
        object: twin,
        bone: fixture.low,
    };
    fixture.run(attach).unwrap();
    let new = fixture.world().get::<EditableMesh>(twin).unwrap();
    assert_ne!(new.path, path);
    assert_eq!(fixture.stored().weights(), before.weights());
}

#[test]
fn what_an_animation_shows_is_not_kept() {
    let mut fixture = Fixture::new();
    let high = fixture.high;
    let place = *fixture.world().get::<Transform>(high).unwrap();
    let shown = Transform {
        rotation: Quat::from_rotation_z(1.5),
        ..place
    };
    let world = fixture.engine.world_mut();
    let end = Bone {
        name: "end".to_owned(),
    };
    let end = world.spawn((end, Transform::at(Vec3::Y), ChildOf(high)));
    let end = end.unwrap();
    world.insert(high, shown).unwrap();
    world.insert(high, Previewed { place, shown }).unwrap();
    fixture.update();
    fixture.attach();
    Previewed::take_back(fixture.engine.world_mut(), high);
    fixture.update();
    assert!(is_close(fixture.bounds(), UP), "{:?}", fixture.bounds());

    let world = fixture.engine.world_mut();
    world.insert(high, shown).unwrap();
    world.insert(high, Previewed { place, shown }).unwrap();
    fixture.run(RemoveBone(high)).unwrap();
    let place = *fixture.world().get::<Transform>(end).unwrap();
    assert!(place.translation.abs_diff_eq(Vec3::Y * 2.0, 1e-5));
}

#[test]
fn a_mesh_finds_its_own_skeleton_among_others() {
    let mut fixture = Fixture::new();
    let world = fixture.engine.world_mut();
    let bone = |name: &str| Bone {
        name: name.to_owned(),
    };
    let model = world.spawn(Transform::default()).unwrap();
    let hip = (bone("hip"), Transform::default(), ChildOf(model));
    let hip = world.spawn(hip).unwrap();
    let other = (bone("high"), Transform::default(), ChildOf(hip));
    world.spawn(other).unwrap();
    world.insert(fixture.post, ChildOf(model)).unwrap();
    fixture.update();
    fixture.attach();
    let names = ["low", "high"].into_iter();
    let found = find_around(fixture.world(), fixture.post, names);
    assert_eq!(found, [Some(fixture.low), Some(fixture.high)]);
}

/// A model with its own bones, and an object that draws a mesh. Returns the object.
///
/// # Arguments
///
/// * `fixture` - Where to add it.
/// * `mesh` - What is drawn.
/// * `binding` - How it follows the bones.
fn add_copy(fixture: &mut Fixture, mesh: &EditableMesh, binding: &Binding) -> Entity {
    let world = fixture.engine.world_mut();
    let model = world.spawn(Transform::default()).unwrap();
    let mut parent = model;
    for name in ["low", "high"] {
        let name = name.to_owned();
        let bone = (Bone { name }, Transform::default(), ChildOf(parent));
        parent = world.spawn(bone).unwrap();
    }
    let place = Transform::default();
    let copy = (
        mesh.clone(),
        Skin::default(),
        binding.clone(),
        place,
        ChildOf(model),
    );
    world.spawn(copy).unwrap()
}

/// The mesh of an object, with its path.
///
/// # Arguments
///
/// * `fixture` - Where the object is.
/// * `object` - What draws it.
fn mesh_of(fixture: &Fixture, object: Entity) -> (String, EditMesh) {
    let mesh = fixture.world().get::<EditableMesh>(object).unwrap();
    let assets = fixture.world().resource::<Assets>().unwrap();
    let stored = assets.get::<StoredMesh>(&mesh.path).unwrap();
    (mesh.path.clone(), EditMesh::clone(&stored.0))
}

/// Two copies of a model draw the same mesh, each with its own bones.
#[test]
fn removing_a_bone_leaves_the_other_users_of_the_mesh() {
    let mut fixture = Fixture::new();
    fixture.attach();
    let world = fixture.world();
    let mesh = EditableMesh::clone(&world.get(fixture.post).unwrap());
    let binding = Binding::clone(&world.get(fixture.post).unwrap());
    let copy = add_copy(&mut fixture, &mesh, &binding);
    fixture.update();
    let undo = fixture.run(RemoveBone(fixture.high)).unwrap();
    let groups = |object| mesh_of(&fixture, object).1.weights().groups().to_vec();
    assert_eq!(groups(fixture.post), ["low"]);
    assert_eq!(groups(copy), ["low", "high"]);
    undo.apply(fixture.engine.world_mut()).unwrap();
    assert_eq!(mesh_of(&fixture, fixture.post).0, mesh.path);
}

/// Their files have the same name, in two folders.
#[test]
fn removing_a_bone_copies_each_shared_mesh_apart() {
    let mut fixture = Fixture::new();
    fixture.attach();
    let world = fixture.world();
    let binding = Binding::clone(&world.get(fixture.post).unwrap());
    let (path, first) = mesh_of(&fixture, fixture.post);
    let mut second = first.clone();
    second.set_materials(vec!["second".to_owned()]);
    let first = EditableMesh { path };
    let path = first.path.replace("meshes/", "models/");
    assert_ne!(path, first.path);
    let world = fixture.engine.world_mut();
    let replace = ReplaceMesh::new(&path, second.clone());
    Box::new(replace).apply(world).unwrap();
    let shared = EditableMesh { path };
    let place = (Transform::at(Vec3::Y), ChildOf(fixture.low));
    let skin = Skin::default();
    let other = (shared.clone(), skin, binding.clone(), place.0, place.1);
    let other = world.spawn(other).unwrap();
    for mesh in [&first, &shared] {
        add_copy(&mut fixture, mesh, &binding);
    }
    fixture.update();
    fixture.run(RemoveBone(fixture.high)).unwrap();
    let (post_path, post) = mesh_of(&fixture, fixture.post);
    let (other_path, other) = mesh_of(&fixture, other);
    assert_eq!(other.weights().groups(), ["low"]);
    assert_ne!(post_path, other_path);
    assert!(post.materials().is_empty());
    assert_eq!(other.materials(), second.materials());
}
