use bevy_reflect::Reflect;
use ecs::{ChildOf, Component, ComponentDescriptor, Entity, Host, Value, World};
use engine_api::{
    Batch, Command, CommandError, Despawn, DespawnAll, Duplicate, EnableComponent, RemoveComponent,
    SetComponent, Spawn, SpawnThen,
};
use serde_json::json;

#[derive(Component, Reflect, Default)]
#[component(id = "test.lamp")]
struct Lamp {
    power: f32,
    color: String,
}

#[derive(Component, Reflect, Default)]
#[component(id = "test.aims_at", relation = "detach")]
struct AimsAt(Entity);

#[derive(Component, Reflect, Default)]
#[component(id = "test.owned_by", relation = "despawn")]
struct OwnedBy(Entity);

fn world() -> World {
    let mut world = World::new();
    world.register::<Lamp>().unwrap();
    world.register::<AimsAt>().unwrap();
    world.register::<OwnedBy>().unwrap();
    world.register::<ChildOf>().unwrap();
    world
}

/// A red lamp.
///
/// # Arguments
///
/// * `power` - Its power.
fn lamp(power: f32) -> Lamp {
    let color = "red".to_owned();
    Lamp { power, color }
}

/// Applies a command that must work, and returns the one that undoes it.
///
/// # Arguments
///
/// * `world` - The world to change.
/// * `command` - The command.
fn apply(world: &mut World, command: impl Command + 'static) -> Box<dyn Command> {
    Box::new(command).apply(world).expect("the command works")
}

/// The error of a command that must be refused.
///
/// # Arguments
///
/// * `world` - The world to change.
/// * `command` - The command.
fn error(world: &mut World, command: impl Command + 'static) -> CommandError {
    let result = Box::new(command).apply(world);
    result.err().expect("the command is refused")
}

/// A command that changes the lamp of an entity.
///
/// # Arguments
///
/// * `entity` - The entity.
/// * `value` - The new lamp.
fn set(entity: Entity, value: Value) -> SetComponent {
    let component = Lamp::ID.to_owned();
    SetComponent {
        entity,
        component,
        value,
    }
}

/// Every component of every entity.
///
/// # Arguments
///
/// * `world` - The world.
fn content(world: &World) -> Vec<(Entity, &'static str, Value, Option<bool>)> {
    let entities = world.entities();
    let parts = entities.flat_map(|entity| {
        let ids = world.component_ids(entity).into_iter();
        ids.map(move |id| {
            let value = world.value(entity, id).unwrap().unwrap();
            (entity, id, value, world.is_enabled_by_id(entity, id))
        })
    });
    parts.collect()
}

/// Checks that undo and redo give back exactly what was there.
///
/// # Arguments
///
/// * `world` - The world to change.
/// * `command` - The command.
fn check_round_trip(world: &mut World, command: impl Command + 'static) {
    let before = content(world);
    let undo = apply(world, command);
    let after = content(world);
    assert_ne!(before, after);
    let redo = undo.apply(world).unwrap();
    assert_eq!(content(world), before);
    let undo = redo.apply(world).unwrap();
    assert_eq!(content(world), after);
    undo.apply(world).unwrap();
    assert_eq!(content(world), before);
}

#[test]
fn a_component_is_set_and_put_back() {
    let mut world = world();
    let entity = world.spawn(lamp(1.0)).unwrap();
    check_round_trip(&mut world, set(entity, json!({ "power": 2.0 })));
    let empty = world.spawn(()).unwrap();
    check_round_trip(&mut world, set(empty, json!({ "power": 2.0 })));
}

#[test]
fn a_removed_component_comes_back_disabled_if_it_was() {
    let mut world = world();
    let entity = world.spawn(lamp(1.0)).unwrap();
    world.set_enabled::<Lamp>(entity, false);
    check_round_trip(&mut world, RemoveComponent::new::<Lamp>(entity));
}

#[test]
fn a_component_is_hidden_and_shown() {
    let mut world = world();
    let entity = world.spawn(lamp(1.0)).unwrap();
    let hide = EnableComponent {
        entity,
        component: Lamp::ID.to_owned(),
        enabled: false,
    };
    check_round_trip(&mut world, hide);
}

#[test]
fn a_removed_entity_comes_back_with_its_children_and_what_aimed_at_it() {
    let mut world = world();
    let parent = world.spawn(lamp(1.0)).unwrap();
    let child = world.spawn((lamp(2.0), ChildOf(parent))).unwrap();
    let grandchild = world.spawn((ChildOf(child), AimsAt(parent))).unwrap();
    let other = world.spawn(AimsAt(child)).unwrap();
    check_round_trip(&mut world, Despawn(parent));
    assert_eq!(world.sources::<ChildOf>(child), [grandchild]);
    assert_eq!(world.sources::<AimsAt>(child), [other]);
}

#[test]
fn a_parent_is_removed_along_with_its_child_and_another_entity() {
    let mut world = world();
    let parent = world.spawn(lamp(1.0)).unwrap();
    let child = world.spawn((lamp(2.0), ChildOf(parent))).unwrap();
    let other = world.spawn(lamp(3.0)).unwrap();
    check_round_trip(&mut world, DespawnAll(vec![child, parent, other]));
}

#[test]
fn entities_that_depend_on_each_other_are_removed() {
    let mut world = world();
    let owner = world.spawn(lamp(1.0)).unwrap();
    let owned = world.spawn((ChildOf(owner), lamp(2.0))).unwrap();
    world.insert(owner, OwnedBy(owned)).unwrap();
    apply(&mut world, DespawnAll(vec![owner, owned]));
    assert!(!world.is_alive(owner) && !world.is_alive(owned));
}

#[test]
fn copies_are_removed_and_made_again() {
    let mut world = world();
    let parent = world.spawn(lamp(1.0)).unwrap();
    world.spawn((lamp(2.0), ChildOf(parent))).unwrap();
    check_round_trip(&mut world, Duplicate(vec![parent]));
    let copies = apply(&mut world, Duplicate(vec![parent])).targets();
    assert_eq!(world.sources::<ChildOf>(copies[0]).len(), 1);
}

#[test]
fn entities_get_a_new_parent_as_one_change() {
    let mut world = world();
    let children = [1.0, 2.0].map(|power| world.spawn(lamp(power)).unwrap());
    let group = || SpawnThen {
        spawn: Spawn::default().with(&lamp(0.0)),
        then: Box::new(move |parent| {
            Batch::of(children.map(|child| SetComponent::new(child, &ChildOf(parent))))
        }),
    };
    check_round_trip(&mut world, group());

    let undo = apply(&mut world, group());
    let parents = undo.targets();
    assert_eq!(world.sources::<ChildOf>(parents[0]), children);
    let redo = undo.apply(&mut world).unwrap();
    assert_eq!(redo.targets(), children);
    assert_eq!(redo.apply(&mut world).unwrap().targets(), parents);
}

#[test]
fn a_new_entity_does_not_stay_without_what_follows() {
    let mut world = world();
    let dead = world.spawn(()).unwrap();
    world.despawn(dead);
    let refused = SpawnThen {
        spawn: Spawn::default(),
        then: Box::new(move |_| Batch::of([Despawn(dead)])),
    };
    error(&mut world, refused);
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn a_new_entity_keeps_its_handle_when_it_is_made_again() {
    let mut world = world();
    let undo = apply(&mut world, Spawn::default().with(&lamp(4.0)));
    let entity = undo.targets()[0];
    let redo = undo.apply(&mut world).unwrap();
    assert_eq!(world.entity_count(), 0);
    redo.apply(&mut world).unwrap();
    assert_eq!(world.get::<Lamp>(entity).unwrap().power, 4.0);
}

#[test]
fn a_refused_command_changes_nothing() {
    let mut world = world();
    let parent = world.spawn(lamp(1.0)).unwrap();
    let child = world.spawn(ChildOf(parent)).unwrap();
    let before = content(&world);

    error(&mut world, SetComponent::new(parent, &ChildOf(child)));
    error(&mut world, set(parent, json!({ "power": "a lot" })));
    let unknown = vec![
        (Lamp::ID.to_owned(), json!({})),
        ("test.unknown".to_owned(), json!({})),
    ];
    error(&mut world, Spawn(unknown));
    let batch = Batch(vec![
        Box::new(set(parent, json!({ "power": 5.0 }))),
        Box::new(Despawn(child)),
        Box::new(Despawn(child)),
    ]);
    error(&mut world, batch);
    assert_eq!(content(&world), before);
}

#[test]
fn a_removed_entity_comes_back_after_others_were_created() {
    let mut world = world();
    let entity = world.spawn(lamp(1.0)).unwrap();
    let undo = apply(&mut world, Despawn(entity));
    let other = world.spawn(lamp(2.0)).unwrap();
    undo.apply(&mut world).unwrap();
    assert_eq!(world.get::<Lamp>(entity).unwrap().power, 1.0);
    assert_eq!(world.get::<Lamp>(other).unwrap().power, 2.0);
}

#[test]
fn a_batch_with_a_command_that_panics_changes_nothing() {
    struct Broken;
    impl Command for Broken {
        fn apply(self: Box<Self>, _: &mut World) -> Result<Box<dyn Command>, CommandError> {
            panic!("it is broken")
        }
    }

    let mut world = world();
    let entity = world.spawn(lamp(1.0)).unwrap();
    let before = content(&world);
    let change = set(entity, json!({ "power": 5.0 }));
    let refused = error(&mut world, Batch(vec![Box::new(change), Box::new(Broken)]));
    assert_eq!(refused, CommandError::new("it is broken"));
    assert_eq!(content(&world), before);
}

#[test]
fn a_component_renamed_by_a_reload_comes_back() {
    let mut world = world();
    let entity = world.spawn(lamp(3.0)).unwrap();
    let new = ComponentDescriptor::of::<Lamp>();
    let mut old = new;
    old.id = "test.old_lamp";
    let prepared = world.prepare_components(&[old]).unwrap();
    world.commit_components(prepared);
    let undo = apply(&mut world, Despawn(entity));

    let prepared = world.prepare_components(&[new]).unwrap();
    world.commit_components(prepared);
    undo.apply(&mut world).unwrap();
    assert_eq!(world.get::<Lamp>(entity).unwrap().power, 3.0);
}

#[test]
fn a_batch_is_undone_as_one() {
    let mut world = world();
    let entity = world.spawn(lamp(1.0)).unwrap();
    let batch = Batch(vec![
        Box::new(set(entity, json!({ "power": 2.0 }))),
        Box::new(set(entity, json!({ "power": 3.0 }))),
        Box::new(Despawn(entity)),
    ]);
    check_round_trip(&mut world, batch);
}

#[test]
fn entities_that_depend_on_each_other_are_removed_together() {
    let mut world = world();
    let root = world.spawn(lamp(1.0)).unwrap();
    let child = world.spawn((lamp(2.0), ChildOf(root))).unwrap();
    let grandchild = world.spawn((lamp(3.0), ChildOf(child))).unwrap();
    let other = world.spawn(lamp(4.0)).unwrap();
    let owner = world.spawn(OwnedBy(other)).unwrap();
    world.insert(other, ChildOf(owner)).unwrap();
    let all = vec![grandchild, other, root, owner, child, root];
    check_round_trip(&mut world, DespawnAll(all.clone()));
    apply(&mut world, DespawnAll(all));
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn what_undo_keeps_is_counted() {
    let mut world = world();
    let color = "red".repeat(1000);
    let entity = world.spawn(Lamp { power: 1.0, color }).unwrap();
    let undo = apply(&mut world, set(entity, json!({ "power": 2.0 })));
    assert!((3000..4000).contains(&undo.bytes()), "{}", undo.bytes());
    undo.apply(&mut world).unwrap();
    let undo = apply(&mut world, Batch(vec![Box::new(Despawn(entity))]));
    assert!((3000..4000).contains(&undo.bytes()), "{}", undo.bytes());
}
