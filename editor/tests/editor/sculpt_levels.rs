//! Sculptures with several levels of details.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_areas::move_to;
use crate::sculpting::{PATH, add_ball, open_ball, ready, stroke, take_brush};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, Relief, StoredMesh, names};
use editor_api::egui::{Key, Modifiers, Vec2, vec2};
use engine_api::Assets;
use engine_api::ecs::Entity;
use mesh_levels_types::{Levels, with_level_count};
use mesh_testing::cube;
use modeling_types::{ModifiedMeshes, Recipe, Sculpture, modifiers_of};
use scene_types::{DrawnMeshes, Mesh};
use serde_json::{Value, json};
use std::sync::Arc;

const MODIFIER: &str = "modifier.multiresolution";

/// The levels that an object shows and lets the user sculpt, with how many its mesh has.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - The object.
fn levels(window: &Window, object: Entity) -> [u32; 3] {
    let world = window.state().world();
    let modifier = modifiers_of(world, object)[0];
    let settings = world.value(modifier, MODIFIER).unwrap().unwrap();
    let level = |name: &str| settings[name].as_u64().unwrap() as u32;
    let count = mesh(window, object).relief().map_or(0, Relief::level_count);
    [level("levels"), level("sculpt_levels"), count]
}

/// The mesh that the user sculpts.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - The object.
fn sculpted(window: &Window, object: Entity) -> Arc<EditMesh> {
    let recipe = Recipe::to_sculpt(window.state().world(), object).unwrap();
    Sculpture::new(recipe).unwrap().mesh
}

/// Checks that the renderer has the level that the user sculpts.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - The object.
fn assert_level_drawn(window: &Window, object: Entity) {
    let expected = sculpted(window, object).parts_to_move(|_| true).remove(0);
    let world = window.state().world();
    let drawn = world.get::<DrawnMeshes>(object).unwrap();
    let assets = world.resource::<Assets>().unwrap();
    let drawn = assets.get::<Mesh>(&drawn.0[0].mesh).unwrap();
    let [drawn, expected] = [drawn, &expected.mesh].map(|mesh| mesh.vertices());
    assert_eq!(drawn.len(), expected.len());
    for (drawn, expected) in drawn.iter().zip(expected) {
        let gap = (0..3).map(|axis| (drawn.position[axis] - expected.position[axis]).abs());
        assert!(gap.fold(0.0, f32::max) < 1e-3);
    }
}

/// Presses a key over the sculpture, and waits for what it does.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `modifiers` - The keys that are held.
/// * `key` - The key.
fn press_over(window: &mut Window, modifiers: Modifiers, key: Key) {
    move_to(window, Modifiers::NONE, Vec2::ZERO, None);
    press(window, modifiers, key);
    ready(window);
}

/// A ball that has one more level, which is sculpted.
fn open_level() -> (Window, Entity) {
    let (mut window, object) = open_ball();
    open_tab(&mut window, "Maillage");
    click(&mut window, "Subdiviser");
    ready(&mut window);
    (window, object)
}

#[test]
fn a_stroke_on_a_level_leaves_the_mesh_below() {
    let (mut window, object) = open_ball();
    let start = mesh(&window, object);
    open_tab(&mut window, "Maillage");
    click(&mut window, "Subdiviser");
    ready(&mut window);
    assert_eq!(levels(&window, object), [1, 1, 1]);
    let before = mesh(&window, object);
    let faces = sculpted(&window, object).count(Domain::Face);
    assert_eq!(faces, start.count(Domain::Corner));
    assert_level_drawn(&window, object);

    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    let after = mesh(&window, object);
    assert_eq!(after.positions(), start.positions());
    assert!(after.relief() != before.relief());
    assert_level_drawn(&window, object);
    undo(&mut window);
    ready(&mut window);
    assert!(*mesh(&window, object) == *before);
    assert_level_drawn(&window, object);
    redo(&mut window);
    ready(&mut window);
    assert!(*mesh(&window, object) == *after);
    assert_level_drawn(&window, object);
    for _ in 0..2 {
        undo(&mut window);
    }
    ready(&mut window);
    assert!(*mesh(&window, object) == *start);
    assert!(modifiers_of(window.state().world(), object).is_empty());
    no_message(&window);
}

#[test]
fn the_keys_go_from_a_level_to_another() {
    let (mut window, object) = open_level();
    press_over(&mut window, Modifiers::ALT, Key::Num1);
    assert_eq!(levels(&window, object), [1, 0, 1]);
    let before = mesh(&window, object);
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    let after = mesh(&window, object);
    assert_ne!(after.positions(), before.positions());
    assert!(after.relief() == before.relief());
    press_over(&mut window, Modifiers::ALT, Key::Num1);
    assert_eq!(levels(&window, object), [1, 0, 1]);
    for expected in [[1, 1, 1], [1, 1, 1]] {
        press_over(&mut window, Modifiers::ALT, Key::Num2);
        assert_eq!(levels(&window, object), expected);
    }
    press_over(&mut window, Modifiers::COMMAND, Key::Num2);
    assert_eq!(levels(&window, object), [2, 2, 2]);
    assert_level_drawn(&window, object);
    press_over(&mut window, Modifiers::COMMAND, Key::Num0);
    assert_eq!(levels(&window, object), [2, 0, 2]);
    no_message(&window);
}

#[test]
fn the_mask_of_a_level_protects_it() {
    let (mut window, object) = open_level();
    press_over(&mut window, Modifiers::COMMAND, Key::I);
    let masked = mesh(&window, object);
    assert!(masked.values::<f32>(Domain::Vertex, names::MASK).is_none());
    let mask = sculpted(&window, object);
    let mask = mask.values::<f32>(Domain::Vertex, names::MASK).unwrap();
    assert!(mask.iter().all(|it| *it > 0.99));
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    assert!(*mesh(&window, object) == *masked);
}

#[test]
fn the_menu_changes_the_levels() {
    let (mut window, object) = open_ball();
    let deep = with_level_count(&cube(), 2);
    let faces = Levels::new(&deep, 2).raised(&deep, 2);
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(Arc::new(faces)));
    drop(assets);
    ready(&mut window);
    open_tab(&mut window, "Maillage");
    let choose = |window: &mut Window, line: &str| {
        click(window, "Changer les niveaux");
        click(window, line);
        ready(window);
    };
    choose(&mut window, "Dé-subdiviser");
    assert_eq!(levels(&window, object), [1, 1, 1]);
    assert_eq!(mesh(&window, object).count(Domain::Face), 24);
    choose(&mut window, "Reconstruire les niveaux");
    assert_eq!(levels(&window, object), [2, 2, 2]);
    let small = mesh(&window, object);
    assert_eq!(small.count(Domain::Face), 6);
    choose(&mut window, "Appliquer à la base");
    assert_ne!(mesh(&window, object).positions(), small.positions());
    press_over(&mut window, Modifiers::ALT, Key::Num1);
    choose(&mut window, "Supprimer les niveaux supérieurs");
    assert_eq!(levels(&window, object), [1, 1, 1]);
    choose(&mut window, "Subdiviser sans arrondir");
    assert_eq!(levels(&window, object), [2, 2, 2]);
    no_message(&window);
}

#[test]
fn the_faces_of_a_level_cannot_change() {
    let (mut window, object) = open_level();
    let before = mesh(&window, object);
    take_brush(&mut window, "Densité");
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    ready(&mut window);
    assert_eq!(mesh(&window, object).positions(), before.positions());
    assert_eq!(levels(&window, object), [1, 1, 1]);
}

#[test]
fn an_ai_sculpts_on_a_level() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let one = |action: &str, settings: Value| json!([{ "action": action, "settings": settings }]);
    run(
        &mut session,
        one("mesh.choose_levels", json!({ "sculpted": 2 })),
    );
    assert_eq!(levels(&session.window, object), [2, 2, 2]);
    let before = mesh(&session.window, object);
    let stroke = json!({
        "brush": "sculpt.draw",
        "points": [[0.0, 41.0, 0.0], [0.1, 41.0, 0.0]],
        "radius": 0.3,
        "strength": 1.0,
    });
    run(&mut session, one("sculpt.sculpt", stroke));
    let after = mesh(&session.window, object);
    assert_eq!(after.positions(), before.positions());
    assert!(after.relief() != before.relief());
    run(
        &mut session,
        one("mesh.change_levels", json!({ "change": "ApplyBase" })),
    );
    assert_ne!(
        mesh(&session.window, object).positions(),
        before.positions()
    );
    let refused = one("mesh.change_levels", json!({ "change": "Unsubdivide" }));
    let refused = json!({ "label": "Non", "actions": refused });
    let error = session.refused("run_actions", refused);
    assert!(error.contains("plus grandes"), "{error}");
}

#[test]
fn the_scene_shows_its_own_level() {
    let (mut window, object) = open_level();
    press_over(&mut window, Modifiers::ALT, Key::Num1);
    open_workspace(&mut window, "Modélisation");
    ready(&mut window);
    let modified = window.state().world().resource::<ModifiedMeshes>().unwrap();
    let shown = modified.0[&object].mesh.count(Domain::Face);
    assert_eq!(shown, mesh(&window, object).count(Domain::Corner));
}

#[test]
fn the_faces_of_a_sculpture_with_levels_are_not_made_again() {
    let (mut window, object) = open_level();
    let before = mesh(&window, object);
    press_over(&mut window, Modifiers::COMMAND, Key::R);
    assert!(*mesh(&window, object) == *before);
    press_over(&mut window, Modifiers::ALT, Key::Num1);
    let before = mesh(&window, object);
    press_over(&mut window, Modifiers::COMMAND, Key::R);
    assert!(*mesh(&window, object) == *before);
    no_message(&window);
}

#[test]
fn the_keys_turn_the_modifier_on_again() {
    let (mut window, object) = open_level();
    let modifier = modifiers_of(window.state().world(), object)[0];
    let world = window.state_mut().world_mut();
    world.set_enabled_by_id(modifier, MODIFIER, false);
    ready(&mut window);
    let faces = |window: &Window| sculpted(window, object).count(Domain::Face);
    let few = faces(&window);
    press_over(&mut window, Modifiers::ALT, Key::Num2);
    assert!(faces(&window) > few);
    no_message(&window);
}

/// The modifier still says that the last level is the one to sculpt.
#[test]
fn the_levels_of_a_modifier_that_is_off_are_not_deleted() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let one = |action: &str, settings: Value| json!([{ "action": action, "settings": settings }]);
    run(
        &mut session,
        one("mesh.choose_levels", json!({ "sculpted": 2 })),
    );
    let turn_off = |session: &mut Session| {
        let world = session.window.state_mut().world_mut();
        let modifier = modifiers_of(world, object)[0];
        world.set_enabled_by_id(modifier, MODIFIER, false);
        ready(&mut session.window);
    };
    turn_off(&mut session);
    let delete = one("mesh.change_levels", json!({ "change": "DeleteHigher" }));
    let refused = json!({ "label": "Non", "actions": delete });
    session.refused("run_actions", refused);
    assert_eq!(levels(&session.window, object), [2, 2, 2]);
    run(
        &mut session,
        one("mesh.change_levels", json!({ "change": "ApplyBase" })),
    );
    assert_eq!(levels(&session.window, object), [2, 2, 2]);
    run(
        &mut session,
        one("mesh.choose_levels", json!({ "sculpted": 1 })),
    );
    turn_off(&mut session);
    run(&mut session, delete);
    assert_eq!(levels(&session.window, object), [1, 1, 1]);
}
