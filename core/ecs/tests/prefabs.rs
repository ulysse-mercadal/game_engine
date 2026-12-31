mod common;

use bevy_reflect::Reflect;
use common::{Name, Position, Velocity};
use ecs::{
    Change, ChildOf, Component, ComponentDescriptor, EcsError, Entity, Host, MigrationError,
    Prefab, PrefabInstance, Relation, Value, World,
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

/// A lamp.
///
/// # Arguments
///
/// * `range` - Its range.
/// * `power` - Its power.
fn lamp(range: f32, power: f32) -> Lamp {
    Lamp { range, power }
}

/// A post with a lamp on it, that aims at the post.
///
/// # Arguments
///
/// * `world` - The world.
fn street_light(world: &mut World) -> [Entity; 2] {
    let post = world.spawn(Position(1.0)).unwrap();
    let bulb = (lamp(1.0, 1.0), ChildOf(post), AimsAt(post));
    let bulb = world.spawn(bulb).unwrap();
    [post, bulb]
}

/// The child of an entity that has a single one.
///
/// # Arguments
///
/// * `world` - The world.
/// * `parent` - The entity.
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

/// References inside of the tree stay inside of the copy.
#[test]
fn an_instance_is_a_complete_copy() {
    let (world, model, [root, _]) = street();
    let bulb = only_child(&world, root);
    assert_ne!(bulb, model[1]);
    assert_eq!(world.get::<Position>(root).unwrap().0, 1.0);
    assert_eq!(*world.get::<Lamp>(bulb).unwrap(), lamp(1.0, 1.0));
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

/// The first instance has no bulb, and must not get it back. Saving again without any
/// change adds nothing.
#[test]
fn entities_are_added_and_removed_with_the_prefab() {
    let (mut world, [model, model_bulb], [first, second]) = street();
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
        Err(EcsError::PrefabNotATree)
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

    /// Turns the number of the first version into a struct.
    ///
    /// # Arguments
    ///
    /// * `old` - The saved data.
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

#[test]
fn an_entity_that_left_the_tree_is_kept() {
    let (mut world, [model, bulb], [first, _]) = street();
    world.remove::<ChildOf>(bulb);
    world.save_prefab("light", model).unwrap();
    assert!(world.is_alive(bulb));
    assert!(!world.has::<PrefabInstance>(bulb));
    assert!(world.sources::<ChildOf>(first).is_empty());
}

#[test]
fn what_was_done_by_hand_survives_the_removal_of_a_node() {
    let (mut world, [model, model_bulb], [first, second]) = street();
    let [changed, parent] = [first, second].map(|root| only_child(&world, root));
    let untouched = world.spawn_prefab("light").unwrap();
    world.get_mut::<Lamp>(changed).unwrap().power = 9.0;
    let moth = world.spawn(ChildOf(parent)).unwrap();

    world.despawn(model_bulb);
    world.save_prefab("light", model).unwrap();
    assert_eq!(world.get::<Lamp>(changed).unwrap().power, 9.0);
    assert!(world.is_alive(moth));
    assert!(!world.has::<PrefabInstance>(changed));
    assert!(world.sources::<ChildOf>(untouched).is_empty());
}

#[test]
fn a_relation_to_the_outside_is_not_saved() {
    let mut world = World::new();
    let sky = world.spawn(()).unwrap();
    let [post, bulb] = street_light(&mut world);
    world.insert(bulb, AimsAt(sky)).unwrap();
    world.save_prefab("light", post).unwrap();
    let copy = world.spawn_prefab("light").unwrap();
    assert!(!world.has::<AimsAt>(only_child(&world, copy)));
    let added = ("test.aims_at".to_owned(), Change::Added);
    assert_eq!(world.prefab_changes(bulb).unwrap(), [added]);
}

#[test]
fn two_nodes_can_exchange_their_places() {
    let (mut world, [model, bulb], [first, _]) = street();
    let switch = world.spawn((Name("switch".into()), ChildOf(bulb))).unwrap();
    world.save_prefab("light", model).unwrap();
    world.insert(switch, ChildOf(model)).unwrap();
    world.insert(bulb, ChildOf(switch)).unwrap();
    world.save_prefab("light", model).unwrap();

    let switch = only_child(&world, first);
    assert!(world.has::<Name>(switch));
    assert!(world.has::<Lamp>(only_child(&world, switch)));
}

#[test]
fn a_part_of_an_instance_cannot_replace_the_whole() {
    let (mut world, [_, bulb], _) = street();
    let inside = Err(EcsError::PrefabInsideItself("light".to_owned()));
    assert_eq!(world.save_prefab("light", bulb), inside);
    let added = world.spawn(ChildOf(bulb)).unwrap();
    assert_eq!(world.save_prefab("light", added), inside);
    assert_eq!(world.save_prefab("bulb", bulb), Ok(()));
}

#[test]
fn a_prefab_must_be_a_tree() {
    let (mut world, ..) = street();
    let mut prefab = world.prefab("light").unwrap().clone();
    prefab.nodes.get_mut(&1).unwrap().parent = Some(1);
    assert_eq!(
        world.set_prefab("light", prefab),
        Err(EcsError::PrefabNotATree)
    );
    assert!(world.spawn_prefab("light").is_ok());
}

#[test]
fn a_removed_prefab_is_forgotten() {
    let (mut world, [model, _], [first, _]) = street();
    assert!(world.remove_prefab("light").is_some());
    assert!(!world.has::<PrefabInstance>(first));
    world.insert(model, Position(8.0)).unwrap();
    world.save_prefab("light", model).unwrap();
    assert_eq!(world.get::<Position>(first).unwrap().0, 1.0);
}

/// The same file can also be read again after the reload.
#[test]
fn prefabs_follow_renamed_components() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.place")]
    struct Place(f32);

    let mut world = World::new();
    let mut old = ComponentDescriptor::of::<Place>();
    old.id = "test.old_place";
    world.register_descriptor(old).unwrap();
    let text = r#"{ "nodes": { "0": { "parent": null, "components": {
        "test.old_place": { "version": 1, "enabled": true, "value": 3.0 }
    } } } }"#;
    let prefab: Prefab = serde_json::from_str(text).unwrap();
    world.set_prefab("light", prefab.clone()).unwrap();

    let descriptor = ComponentDescriptor::of::<Place>();
    let prepared = world.prepare_components(&[descriptor]).unwrap();
    world.commit_components(prepared);
    let copy = world.spawn_prefab("light").unwrap();
    assert_eq!(world.get::<Place>(copy).unwrap().0, 3.0);

    world.set_prefab("light", prefab).unwrap();
    assert_eq!(world.get::<Place>(copy).unwrap().0, 3.0);
    assert!(world.prefab_changes(copy).unwrap().is_empty());
}

#[test]
fn the_place_in_the_tree_can_be_reverted() {
    let (mut world, _, [first, second]) = street();
    let bulb = only_child(&world, first);
    world.insert(bulb, ChildOf(second)).unwrap();
    let moved = ("engine.child_of".to_owned(), Change::Field(String::new()));
    assert_eq!(world.prefab_changes(bulb).unwrap(), [moved]);
    assert_eq!(world.revert_to_prefab(bulb, "engine.child_of"), Ok(true));
    assert_eq!(only_child(&world, first), bulb);

    world.insert(first, ChildOf(second)).unwrap();
    assert_eq!(world.revert_to_prefab(first, "engine.child_of"), Ok(false));
    assert!(world.has::<ChildOf>(first));
}

/// Position, lamp, relation and children of an entity, without handles.
///
/// # Arguments
///
/// * `world` - The world.
/// * `entity` - The entity.
fn describe(world: &World, entity: Entity) -> String {
    let position = world.value(entity, "test.position");
    let lamp = world.value(entity, "test.lamp");
    let children = world.sources::<ChildOf>(entity).iter();
    let mut children: Vec<_> = children.map(|child| describe(world, *child)).collect();
    children.sort();
    let has_power = world.has::<PoweredBy>(entity);
    format!("({position:?} {lamp:?} {has_power} {children:?})")
}

/// The other instance is changed by hand, which must never be a problem.
#[test]
fn an_untouched_instance_is_the_same_as_a_new_one() {
    for start in 1..if cfg!(miri) { 2 } else { 200_u64 } {
        let mut seed = start.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut below = |limit: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % limit as u64) as usize
        };
        let (mut world, [model, _], [untouched, changed]) = street();
        for _ in 0..60 {
            let root = if below(3) == 0 { changed } else { model };
            let mut tree = vec![root];
            let mut position = 0;
            while let Some(entity) = tree.get(position) {
                tree.extend(world.sources::<ChildOf>(*entity));
                position += 1;
            }
            let entity = tree[below(tree.len())];
            let value = below(100) as f32;
            match below(8) {
                0 => drop(world.spawn((Position(value), ChildOf(entity)))),
                1 => drop(world.insert(entity, lamp(value, value))),
                2 => drop(world.remove::<Lamp>(entity)),
                3 if entity != root => drop(world.despawn(entity)),
                6 if entity != root => {
                    drop(world.insert(entity, PoweredBy(tree[below(tree.len())])))
                }
                4 | 5 if entity != root => {
                    drop(world.insert(entity, ChildOf(tree[below(tree.len())])));
                }
                _ => {
                    world.save_prefab("light", model).unwrap();
                    let new = world.spawn_prefab("light").unwrap();
                    let expected = describe(&world, new);
                    assert_eq!(describe(&world, model), expected, "seed {start}");
                    assert_eq!(describe(&world, untouched), expected, "seed {start}");
                    world.despawn(new);
                }
            }
        }
    }
}

#[derive(Component, Reflect, Default)]
#[component(id = "test.powered_by", relation = "despawn")]
struct PoweredBy(Entity);

/// The handle set by hand has another generation than those of the prefab.
#[test]
fn a_reference_changed_by_hand_is_kept_whole() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.wires")]
    struct Wires {
        first: Entity,
        second: Entity,
    }

    let mut world = World::new();
    let reused = world.spawn(()).unwrap();
    world.despawn(reused);
    let other = world.spawn(()).unwrap();
    let [post, bulb] = street_light(&mut world);
    let wires = |first, second| Wires { first, second };
    world.insert(post, wires(post, post)).unwrap();
    world.save_prefab("light", post).unwrap();
    let copy = world.spawn_prefab("light").unwrap();
    world.get_mut::<Wires>(copy).unwrap().first = other;

    world.insert(post, wires(bulb, bulb)).unwrap();
    world.save_prefab("light", post).unwrap();
    let wires = world.get::<Wires>(copy).unwrap();
    assert_eq!(wires.first, other);
    assert_eq!(wires.second, only_child(&world, copy));
}

#[test]
fn a_relation_between_nodes_can_be_reversed() {
    let (mut world, [post, bulb], [copy, _]) = street();
    world.insert(bulb, PoweredBy(post)).unwrap();
    world.save_prefab("light", post).unwrap();
    world.remove::<PoweredBy>(bulb);
    world.insert(post, PoweredBy(bulb)).unwrap();
    world.save_prefab("light", post).unwrap();
    let copied = world.get::<PoweredBy>(copy).unwrap().target();
    assert_eq!(copied, only_child(&world, copy));
    assert!(!world.has::<PoweredBy>(copied));
}

#[test]
fn what_depends_on_a_removed_node_is_kept() {
    let (mut world, [model, model_bulb], [first, second]) = street();
    let device = world.spawn(PoweredBy(only_child(&world, first))).unwrap();
    world.despawn(model_bulb);
    world.save_prefab("light", model).unwrap();
    assert!(world.is_alive(device));
    assert!(world.sources::<ChildOf>(second).is_empty());
}

#[test]
fn moves_that_clash_with_manual_ones_are_skipped() {
    let mut world = World::new();
    let root = world.spawn(Name("root".into())).unwrap();
    let add = |world: &mut World, name: &str, parent| {
        let node = (Name(name.into()), ChildOf(parent));
        world.spawn(node).unwrap()
    };
    let k = add(&mut world, "k", root);
    let p = add(&mut world, "p", k);
    let y = add(&mut world, "y", p);
    let m = add(&mut world, "m", root);
    let q = add(&mut world, "q", root);
    world.save_prefab("tree", root).unwrap();
    let copy = world.spawn_prefab("tree").unwrap();
    let find = |world: &World, name: &str| {
        let query = world.query::<(Entity, &Name, &PrefabInstance)>();
        let mut found = query
            .iter()
            .filter(|(_, n, i)| n.0 == name && i.root == copy);
        found.next().unwrap().0
    };
    let copied_y = find(&world, "y");
    for name in ["m", "q"] {
        let entity = find(&world, name);
        world.insert(entity, ChildOf(copied_y)).unwrap();
    }

    world.insert(p, ChildOf(m)).unwrap();
    world.insert(y, ChildOf(q)).unwrap();
    assert_eq!(world.save_prefab("tree", root), Ok(()));
    let copied_p = find(&world, "p");
    assert_eq!(world.get::<ChildOf>(copied_y).unwrap().target(), copied_p);
}

#[test]
fn a_part_can_become_a_prefab_and_stay_in_its_instance() {
    let (mut world, [model, model_bulb], [first, _]) = street();
    world.save_prefab("bulb", model_bulb).unwrap();
    world.spawn_prefab("bulb").unwrap();
    let copied = only_child(&world, first);
    world.get_mut::<Lamp>(copied).unwrap().power = 9.0;
    world.insert(model_bulb, lamp(4.0, 4.0)).unwrap();
    world.save_prefab("light", model).unwrap();
    assert_eq!(only_child(&world, first), copied);
    assert_eq!(*world.get::<Lamp>(copied).unwrap(), lamp(4.0, 9.0));
}

/// The numbers of new nodes come after them, and must not start again from zero.
#[test]
fn numbers_of_nodes_that_are_too_large_are_refused() {
    let (mut world, ..) = street();
    let prefab = world.prefab("light").unwrap().clone();
    let mut far = prefab.clone();
    let (_, bulb) = far.nodes.pop_last().unwrap();
    far.nodes.insert(u32::MAX, bulb);
    let used = Prefab {
        next_node: u32::MAX,
        ..prefab
    };
    for broken in [far, used] {
        let refused = world.set_prefab("broken", broken);
        assert!(matches!(refused, Err(EcsError::InvalidEntity(_))));
        assert_eq!(world.prefab("broken"), None);
    }
}

/// The number of the node may come from a scene file.
#[test]
fn an_entity_with_a_node_that_is_too_large_gets_another_one() {
    let (mut world, [model, model_bulb], _) = street();
    let instance = PrefabInstance {
        root: model,
        prefab: "light".to_owned(),
        node: u32::MAX,
    };
    world.insert(model_bulb, instance).unwrap();
    world.save_prefab("light", model).unwrap();
    let node = world.get::<PrefabInstance>(model_bulb).unwrap().node;
    assert_eq!(node, 2);
}
