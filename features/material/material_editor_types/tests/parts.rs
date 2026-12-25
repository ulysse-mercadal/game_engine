use edit_mesh_types::{EditableMesh, StoredMesh};
use editor_api::WorldView;
use engine_api::ecs::{Entity, World};
use engine_api::{Assets, Batch, Command};
use material_editor_types::{ChosenPart, assign, part_names, parts_of, parts_with};
use scene_types::MeshInstance;
use std::sync::Arc;

const MESH: &str = "models/box.mesh";
const WOOD: &str = "materials/Wood.material";

/// Two objects with the same mesh, that has wood twice, and one that comes from a model.
fn world() -> (World, [Entity; 3]) {
    let mut world = World::new();
    let mut mesh = mesh_testing::cube();
    mesh.set_materials([WOOD, "", WOOD].map(str::to_owned).into());
    let mut assets = Assets::default();
    assets.insert(MESH, StoredMesh(Arc::new(mesh)));
    world.insert_resource(assets);
    let shared = || EditableMesh { path: MESH.into() };
    let objects = [
        world.spawn(shared()).unwrap(),
        world.spawn(shared()).unwrap(),
        world.spawn(MeshInstance::default()).unwrap(),
    ];
    let model = MeshInstance {
        mesh: "models/crate.gltf#mesh/0".to_owned(),
        material: WOOD.to_owned(),
    };
    world.insert(objects[2], model).unwrap();
    (world, objects)
}

/// The materials of the parts of an object.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `object` - What has the material.
fn materials(world: &World, object: Entity) -> Vec<String> {
    let parts = parts_of(WorldView::new(world), object).into_iter();
    parts.map(|part| part.material).collect()
}

#[test]
fn a_material_is_replaced_wherever_it_is() {
    let (mut world, [first, second, model]) = world();
    let parts = parts_with(WorldView::new(&world), WOOD);
    assert_eq!(parts.len(), 3, "a mesh that is shared counts once");
    let change = Batch(assign(&parts, "new"));
    let undo = Box::new(change).apply(&mut world).unwrap();
    assert_eq!(materials(&world, first), ["new", "", "new"]);
    assert_eq!(materials(&world, second), ["new", "", "new"]);
    assert_eq!(materials(&world, model), ["new"]);
    undo.apply(&mut world).unwrap();
    assert_eq!(materials(&world, first), [WOOD, "", WOOD]);
    assert_eq!(materials(&world, model), [WOOD]);
}

#[test]
fn a_part_changes_alone() {
    let (mut world, [first, ..]) = world();
    let parts = parts_of(WorldView::new(&world), first);
    assert_eq!(part_names(&parts), ["1. Wood", "2.", "3. Wood"]);
    let change = Batch(assign(&parts[2..], "new"));
    Box::new(change).apply(&mut world).unwrap();
    assert_eq!(materials(&world, first), [WOOD, "", "new"]);
}

#[test]
fn a_mesh_without_materials_has_a_place_for_the_first() {
    let (mut world, [first, ..]) = world();
    let bare = StoredMesh(Arc::new(mesh_testing::cube()));
    world.resource_mut::<Assets>().unwrap().insert(MESH, bare);
    let parts = parts_of(WorldView::new(&world), first);
    assert_eq!(parts.len(), 1);
    Box::new(Batch(assign(&parts, "new")))
        .apply(&mut world)
        .unwrap();
    assert_eq!(materials(&world, first), ["new"]);
}

#[test]
fn the_chosen_part_is_the_one_of_the_object() {
    let (_, [first, second, _]) = world();
    let mut chosen = ChosenPart::default();
    assert_eq!(chosen.of(first, 3), 0);
    chosen.choose(first, 2);
    assert_eq!(chosen.of(first, 3), 2);
    assert_eq!(chosen.of(first, 2), 0, "it was removed");
    assert_eq!(chosen.of(second, 3), 0);
}
