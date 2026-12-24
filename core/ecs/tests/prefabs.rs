mod common;

use bevy_reflect::Reflect;
use common::{Name, Position, Velocity};
use ecs::{
    Change, ChildOf, Component, ComponentDescriptor, EcsError, Entity, MigrationError, Prefab,
    PrefabInstance, Relation, Value, World,
};

#[derive(Component, Reflect, Default, Clone, Debug, PartialEq)]
#[component(id = "test.lamp")]
struct Lamp {
    range: f32,
    power: f32,
}

#[derive(Component, Reflect, Default)]
#[component(id = "test.aims_at", relation = "detach")]
struct AimsAt(Entity);

fn lamp(range: f32, power: f32) -> Lamp {
    Lamp { range, power }
}

/// A post with a lamp on it, that aims at the post.
fn street_light(world: &mut World) -> [Entity; 2] {
    let post = world.spawn(Position(1.0)).unwrap();
    let bulb = (lamp(1.0, 1.0), ChildOf(post), AimsAt(post));
    let bulb = world.spawn(bulb).unwrap();
    [post, bulb]
}

fn only_child(world: &World, parent: Entity) -> Entity {
    let [child] = world.sources::<ChildOf>(parent) else {
        panic!("expected a single child");
    };
    *child
}

/// A saved street light, and two more instances of it.
fn street() -> (World, [Entity; 2], [Entity; 2]) {
    let mut world = World::new();
    let model = street_light(&mut world);
    world.save_prefab("light", model[0]).unwrap();
    let others = [(); 2].map(|()| world.spawn_prefab("light").unwrap());
    (world, model, others)
}

#[test]
fn an_instance_is_a_complete_copy() {
    let (world, model, [root, _]) = street();
    let bulb = only_child(&world, root);
    assert_ne!(bulb, model[1]);
    assert_eq!(world.get::<Position>(root).unwrap().0, 1.0);
    assert_eq!(*world.get::<Lamp>(bulb).unwrap(), lamp(1.0, 1.0));
    // References inside of the tree stay inside of the copy.
    assert_eq!(world.get::<AimsAt>(bulb).unwrap().target(), root);
    assert_eq!(world.entity_count(), 6);
    assert_eq!(world.prefab_changes(bulb).unwrap(), []);
}

#[test]
fn instances_follow_what_was_not_changed_by_hand() {
    let (mut world, [model, model_bulb], [first, second]) = street();
    let [first_bulb, second_bulb] = [first, second].map(|root| only_child(&world, root));
    world.get_mut::<Lamp>(first_bulb).unwrap().power = 9.0;

    world.insert(model_bulb, lamp(5.0, 5.0)).unwrap();
    world.save_prefab("light", model).unwrap();
    assert_eq!(*world.get::<Lamp>(first_bulb).unwrap(), lamp(5.0, 9.0));
    assert_eq!(*world.get::<Lamp>(second_bulb).unwrap(), lamp(5.0, 5.0));
    let power = ("test.lamp".to_owned(), Change::Field("power".to_owned()));
    assert_eq!(world.prefab_changes(first_bulb).unwrap(), [power]);

    assert_eq!(world.revert_to_prefab(first_bulb, "test.lamp"), Ok(true));
    assert_eq!(*world.get::<Lamp>(first_bulb).unwrap(), lamp(5.0, 5.0));
}

#[test]
fn components_added_or_removed_by_hand_stay_so() {
    let (mut world, [model, _], [first, second]) = street();
    world.remove::<Position>(first);
    world.insert(first, Velocity(7.0)).unwrap();
    let change = |id: &str, change| (id.to_owned(), change);
    let expected = [
        change("test.position", Change::Removed),
        change("test.velocity", Change::Added),
    ];
    assert_eq!(world.prefab_changes(first).unwrap(), expected);

    world.insert(model, Position(2.0)).unwrap();
    world.insert(model, Velocity(2.0)).unwrap();
    world.save_prefab("light", model).unwrap();
    assert!(!world.has::<Position>(first));
    assert_eq!(world.get::<Velocity>(first).unwrap().0, 7.0);
    assert_eq!(world.get::<Velocity>(second).unwrap().0, 2.0);

    world.remove::<Velocity>(model);
    world.set_enabled::<Position>(model, false);
    world.save_prefab("light", model).unwrap();
    assert!(world.has::<Velocity>(first));
    assert!(!world.has::<Velocity>(second));
    assert_eq!(world.is_enabled::<Position>(second), Some(false));
}

#[test]
fn entities_are_added_and_removed_with_the_prefab() {
    let (mut world, [model, model_bulb], [first, second]) = street();
    // The first instance has no bulb, and must not get it back.
    world.despawn(only_child(&world, first));
    let switch = (Name("switch".into()), ChildOf(model));
    let switch = world.spawn(switch).unwrap();
    world
        .spawn((Name("wire".into()), ChildOf(model_bulb)))
        .unwrap();
    world.save_prefab("light", model).unwrap();

    let name = world
        .get::<Name>(only_child(&world, first))
        .unwrap()
        .0
        .clone();
    assert_eq!(name, "switch");
    assert_eq!(world.sources::<ChildOf>(second).len(), 2);
    let count = world.entity_count();
    // Saving again without any change adds nothing.
    world.save_prefab("light", model).unwrap();
    assert_eq!(world.entity_count(), count);

    world.despawn(model_bulb);
    world.despawn(switch);
    world.save_prefab("light", model).unwrap();
    assert_eq!(world.entity_count(), 3);
}

#[test]
fn a_child_survives_the_removal_of_its_parent_if_it_moved() {
    let (mut world, [model, model_bulb], [first, _]) = street();
    let wire = world.spawn((Name("wire".into()), ChildOf(model_bulb)));
    let wire = wire.unwrap();
    world.save_prefab("light", model).unwrap();
    world.insert(wire, ChildOf(model)).unwrap();
    world.despawn(model_bulb);
    world.save_prefab("light", model).unwrap();
    assert!(world.has::<Name>(only_child(&world, first)));
}

#[test]
fn the_place_of_an_instance_is_its_own() {
    let (mut world, [model, _], [first, second]) = street();
    world.insert(first, ChildOf(second)).unwrap();
    assert_eq!(world.prefab_changes(first).unwrap(), []);
    world.insert(model, Position(3.0)).unwrap();
    world.save_prefab("light", model).unwrap();
    assert_eq!(world.get::<ChildOf>(first).unwrap().target(), second);
    assert_eq!(world.get::<Position>(first).unwrap().0, 3.0);
}

#[test]
fn prefabs_can_be_written_to_a_file() {
    let (world, ..) = street();
    let text = serde_json::to_string(world.prefab("light").unwrap()).unwrap();
    let mut other = World::new();
    let prefab: Prefab = serde_json::from_str(&text).unwrap();
    let unknown = other.set_prefab("light", prefab.clone());
    assert!(matches!(unknown, Err(EcsError::UnknownComponent(_))));

    other.register::<Position>().unwrap();
    other.register::<Lamp>().unwrap();
    other.register::<ChildOf>().unwrap();
    other.register::<AimsAt>().unwrap();
    other.set_prefab("light", prefab).unwrap();
    let root = other.spawn_prefab("light").unwrap();
    assert!(other.has::<Lamp>(only_child(&other, root)));
}

#[test]
fn an_invalid_prefab_changes_nothing() {
    let (mut world, _, [first, _]) = street();
    let mut prefab = world.prefab("light").unwrap().clone();
    let root = prefab.nodes.get_mut(&Prefab::ROOT).unwrap();
    root.components.get_mut("test.position").unwrap().value = "far".into();
    let invalid = world.set_prefab("light", prefab);
    assert!(matches!(invalid, Err(EcsError::InvalidValue { .. })));
    assert_eq!(
        world.set_prefab("light", Prefab::default()),
        Err(EcsError::PrefabWithoutRoot)
    );
    assert_eq!(world.get::<Position>(first).unwrap().0, 1.0);

    let unknown = Err(EcsError::UnknownPrefab("house".to_owned()));
    assert_eq!(world.spawn_prefab("house"), unknown);
    assert_eq!(world.entity_count(), 6);
}

#[test]
fn prefabs_follow_the_version_of_their_components() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.position", version = 2, migrate = to_v2)]
    struct PositionV2 {
        x: f32,
    }

    fn to_v2(_: u32, old: Value) -> Result<Value, MigrationError> {
        Ok(serde_json::json!({ "x": old }))
    }

    let (mut world, _, [first, _]) = street();
    let descriptor = ComponentDescriptor::of::<PositionV2>();
    let prepared = world.prepare_components(&[descriptor]).unwrap();
    world.commit_components(prepared);
    assert_eq!(world.prefab_changes(first).unwrap(), []);
    let new = world.spawn_prefab("light").unwrap();
    assert_eq!(world.get::<PositionV2>(new).unwrap().x, 1.0);
}

#[test]
fn systems_can_spawn_prefabs() {
    let (mut world, ..) = street();
    world.set_closed(true);
    let root = world.deferred().spawn_prefab("light");
    let missing = world.deferred().spawn_prefab("house");
    world.flush();
    assert_eq!(world.sources::<ChildOf>(root).len(), 1);
    assert!(!world.is_alive(missing));
    assert_eq!(world.take_failures().len(), 1);
}

#[test]
fn an_entity_can_leave_its_prefab() {
    let (mut world, [model, _], [first, _]) = street();
    world.remove::<PrefabInstance>(first);
    world.insert(model, Position(4.0)).unwrap();
    world.save_prefab("light", model).unwrap();
    assert_eq!(world.get::<Position>(first).unwrap().0, 1.0);
    assert_eq!(world.revert_to_prefab(first, "test.position"), Ok(false));
}
