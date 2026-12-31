//! What the workspace of modeling does to whole objects.

use crate::assistant::Session;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh, names};
use editor_api::egui::{Key, Modifiers, pos2};
use engine_api::Assets;
use engine_api::ecs::{ChildOf, Entity};
use glam::{Affine3A, Quat, Vec3};
use modeling_types::{ModifiedMeshes, modifiers_of};
use scene_types::{GlobalTransform, Transform};
use serde_json::{Value, json};
use std::sync::Arc;

/// Runs actions as one change.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `actions` - The actions with their settings.
pub fn run(session: &mut Session, actions: &[(&str, Value)]) -> String {
    let actions = actions.iter();
    let actions =
        actions.map(|(action, settings)| json!({ "action": action, "settings": settings }));
    let actions: Vec<_> = actions.collect();
    let done = session.get(
        "run_actions",
        json!({ "label": "Essai", "actions": actions }),
    );
    session.window.run_steps(2);
    done
}

/// Adds a cube of a meter somewhere.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `name` - What it is called.
/// * `transform` - Where it is.
pub fn add_cube(session: &mut Session, name: &str, transform: Value) -> Entity {
    let cube = json!({ "kind": "mesh.add_cube", "name": name, "transform": transform });
    run(session, &[("mesh.add", cube)]);
    find(session.window.state().world(), name)
}

/// How actions call an object.
///
/// # Arguments
///
/// * `objects` - The objects.
pub fn all<const N: usize>(objects: [Entity; N]) -> Vec<String> {
    objects.iter().map(|object| format!("{object:?}")).collect()
}

/// The mesh of an object.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `object` - The object.
pub fn mesh(session: &Session, object: Entity) -> Arc<EditMesh> {
    let world = session.window.state().world();
    let path = world.get::<EditableMesh>(object).unwrap().path.clone();
    let assets = world.resource::<Assets>().unwrap();
    assets.get::<StoredMesh>(&path).unwrap().0.clone()
}

/// The vertices of an object in the world, in order.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `object` - The object.
fn seen(session: &Session, object: Entity) -> Vec<Vec3> {
    let place = place(session, object);
    let mesh = mesh(session, object);
    let places = mesh.positions().iter();
    places.map(|it| place.transform_point3(*it)).collect()
}

/// Where an object is in the world.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `object` - The object.
pub fn place(session: &Session, object: Entity) -> Affine3A {
    let world = session.window.state().world();
    world.get::<GlobalTransform>(object).unwrap().affine
}

/// Checks that points are at the same places, or almost.
///
/// # Arguments
///
/// * `some` - The points.
/// * `others` - The other ones, in the same order.
fn assert_same(some: &[Vec3], others: &[Vec3]) {
    assert_eq!(some.len(), others.len());
    let pairs = some.iter().zip(others);
    pairs.for_each(|(one, other)| assert!(one.distance(*other) < 1e-4, "{one} is not {other}"));
}

/// The objects that have a mesh to edit.
///
/// # Arguments
///
/// * `session` - The editor.
pub fn objects(session: &Session) -> Vec<Entity> {
    let world = session.window.state().world();
    let objects = world.query::<(Entity, &EditableMesh)>();
    objects.iter().map(|(object, _)| object).collect()
}

/// A place with a turn, a stretch and a mirror.
fn unusual() -> Value {
    json!({
        "translation": [1.0, 2.0, 3.0],
        "rotation": Quat::from_rotation_y(0.8),
        "scale": [2.0, -1.0, 0.5],
    })
}

#[test]
fn objects_are_joined_where_they_are() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", unusual());
    let two = add_cube(&mut session, "Two", json!({ "scale": [2.0, 2.0, 2.0] }));
    let below = json!({ "objects": all([two]), "parent": format!("{one:?}") });
    run(&mut session, &[("scene.set_parent", below)]);
    let child = add_cube(
        &mut session,
        "Child",
        json!({ "translation": [0.0, 5.0, 0.0] }),
    );
    let below = json!({ "objects": all([child]), "parent": format!("{one:?}") });
    run(&mut session, &[("scene.set_parent", below)]);
    let expected = [seen(&session, two), seen(&session, one)].concat();
    let of_child = place(&session, child).translation.into();

    run(
        &mut session,
        &[("mesh.join", json!({ "objects": all([one, two]) }))],
    );
    assert!(!session.window.state().world().is_alive(one));
    assert_same(&seen(&session, two), &expected);
    assert_same(&[place(&session, child).translation.into()], &[of_child]);
    let world = session.window.state().world();
    assert!(world.get::<ChildOf>(two).is_none());
    assert_eq!(world.get::<ChildOf>(child).unwrap().0, two);
    let joined = mesh(&session, two);
    let looks_out = |face: u32| {
        let one = joined.face(face);
        let mut corners = one.vertices();
        let first = if corners.next().unwrap() < 8 { 0 } else { 8 };
        let middle = joined.positions()[first..first + 8].iter().sum::<Vec3>() / 8.0;
        let corner = joined.position(joined.face(face).vertices().next().unwrap());
        (corner - middle).dot(joined.face_normal(face)) > 0.0
    };
    assert!((0..12).all(looks_out));

    undo(&mut session.window);
    assert_eq!(objects(&session).len(), 3);
    assert_same(&seen(&session, two), &expected[..8]);
    let why = json!([{ "action": "mesh.join", "settings": { "objects": all([two]) } }]);
    session.refused("run_actions", json!({ "label": "Non", "actions": why }));
}

#[test]
fn a_mesh_is_divided_in_several_objects() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", unusual());
    let two = add_cube(&mut session, "Two", json!({}));
    let modifier = json!({ "object": format!("{two:?}"), "kind": "modifier.bevel" });
    run(
        &mut session,
        &[
            ("modifier.add", modifier),
            ("mesh.join", json!({ "objects": all([one, two]) })),
        ],
    );
    let together = seen(&session, two);
    let parts = json!({ "objects": all([two]), "by": "LooseParts" });
    run(&mut session, &[("mesh.separate", parts)]);
    let known = objects(&session);
    assert_eq!(known.len(), 2);
    let other = known.into_iter().find(|it| *it != two).unwrap();
    assert_same(
        &[seen(&session, two), seen(&session, other)].concat(),
        &together,
    );
    let world = session.window.state().world();
    assert_eq!(modifiers_of(world, other).len(), 1);
    assert_ne!(modifiers_of(world, other), modifiers_of(world, two));

    undo(&mut session.window);
    assert_eq!(objects(&session), [two]);
    let some = json!({ "object": format!("{two:?}"), "parts": "Faces", "elements": [0] });
    run(
        &mut session,
        &[
            ("mesh.select", some),
            ("mesh.separate", json!({ "objects": all([two]) })),
        ],
    );
    let other = objects(&session).into_iter().find(|it| *it != two);
    let counts = |object| {
        let mesh = mesh(&session, object);
        [Domain::Vertex, Domain::Face].map(|domain| mesh.count(domain))
    };
    assert_eq!(counts(two), [16, 11]);
    assert_eq!(counts(other.unwrap()), [4, 1]);
}

#[test]
fn the_origin_moves_without_the_mesh() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", unusual());
    run(
        &mut session,
        &[("scene.duplicate", json!({ "objects": all([one]) }))],
    );
    let known = objects(&session);
    let other = known.into_iter().find(|it| *it != one).unwrap();
    let moved = json!({ "objects": all([other]), "by": [9.0, 0.0, 0.0] });
    let child = json!({ "name": "Child", "parent": format!("{one:?}") });
    run(
        &mut session,
        &[("scene.move", moved), ("scene.add_entity", child)],
    );
    let child = find(session.window.state().world(), "Child");
    let before = [seen(&session, one), seen(&session, other)];
    let below = place(&session, child).translation;

    let cursor = json!({ "to": "Point", "point": [4.0, 5.0, 6.0] });
    let origin = json!({ "objects": all([one]), "to": "Cursor" });
    run(
        &mut session,
        &[
            ("modeling.place_cursor", cursor),
            ("mesh.set_origin", origin),
        ],
    );
    assert_same(
        &[place(&session, one).translation.into()],
        &[Vec3::new(4.0, 5.0, 6.0)],
    );
    let after = [seen(&session, one), seen(&session, other)];
    assert_same(&after.concat(), &before.concat());
    assert_same(
        &[place(&session, child).translation.into()],
        &[below.into()],
    );
    let middle = json!({ "objects": all([one]), "to": "MeshToOrigin" });
    run(&mut session, &[("mesh.set_origin", middle)]);
    let center = seen(&session, one).iter().sum::<Vec3>() / 8.0;
    assert_same(&[center], &[Vec3::new(4.0, 5.0, 6.0)]);
}

#[test]
fn a_place_goes_in_the_mesh() {
    for (position, rotation, scale) in [
        (true, true, true),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mut session = Session::new();
        let one = add_cube(&mut session, "One", unusual());
        let child = json!({
            "name": "Child", "parent": format!("{one:?}"),
        });
        run(&mut session, &[("scene.add_entity", child)]);
        let child = find(session.window.state().world(), "Child");
        let before = seen(&session, one);
        let below = place(&session, child).translation;
        let parts = json!({
            "objects": all([one]), "position": position, "rotation": rotation, "scale": scale,
        });
        run(&mut session, &[("mesh.apply_place", parts)]);
        assert_same(&seen(&session, one), &before);
        assert_same(
            &[place(&session, child).translation.into()],
            &[below.into()],
        );
        let world = session.window.state().world();
        let left = *world.get::<Transform>(one).unwrap();
        assert_eq!(left.translation == Vec3::ZERO, position);
        assert_eq!(left.rotation == Quat::IDENTITY, rotation);
        assert_eq!(left.scale == Vec3::ONE, scale);
    }
}

#[test]
fn a_place_that_cannot_go_in_the_mesh_is_refused() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", unusual());
    run(
        &mut session,
        &[("scene.duplicate", json!({ "objects": all([one]) }))],
    );
    let before = seen(&session, one);
    let apply = json!([{ "action": "mesh.apply_place", "settings": { "objects": all([one]) } }]);
    let refused = session.refused("run_actions", json!({ "label": "Non", "actions": apply }));
    assert!(refused.contains("le même maillage"), "{refused}");
    assert_same(&seen(&session, one), &before);
}

#[test]
fn modifiers_are_copied_then_become_the_mesh() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", json!({}));
    let two = add_cube(&mut session, "Two", json!({}));
    let add = |object: Entity, kind| {
        let settings = json!({ "object": format!("{object:?}"), "kind": kind });
        ("modifier.add", settings)
    };
    run(
        &mut session,
        &[
            add(one, "modifier.mirror"),
            add(two, "modifier.subdivision"),
            add(two, "modifier.bevel"),
            ("modifier.copy", json!({ "objects": all([one, two]) })),
        ],
    );
    let kinds = |object| {
        let world = session.window.state().world();
        let modifiers = modifiers_of(world, object).into_iter();
        let is = |it, id: &str| world.save_component(it, id).is_some();
        let kinds = modifiers.map(|it| [is(it, "modifier.subdivision"), is(it, "modifier.bevel")]);
        kinds.collect::<Vec<_>>()
    };
    assert_eq!(kinds(one), [[true, false], [false, true]]);
    assert_eq!(kinds(two), kinds(one));

    run(
        &mut session,
        &[("mesh.convert", json!({ "objects": all([one]) }))],
    );
    assert!(modifiers_of(session.window.state().world(), one).is_empty());
    assert!(mesh(&session, one).count(Domain::Face) > 24);
    assert_eq!(mesh(&session, two).count(Domain::Face), 6);
    undo(&mut session.window);
    assert_eq!(modifiers_of(session.window.state().world(), one).len(), 2);
    assert_eq!(mesh(&session, one).count(Domain::Face), 6);
}

#[test]
fn objects_are_shaded_and_put_back() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", unusual());
    let shade = json!({ "objects": all([one]), "shading": "SmoothByAngle" });
    let reset = json!({ "objects": all([one]), "position": false });
    run(
        &mut session,
        &[
            ("mesh.shade_objects", shade),
            ("modeling.reset_place", reset),
        ],
    );
    let shaded = mesh(&session, one);
    let sharp = shaded.values::<bool>(Domain::Edge, names::SHARP).unwrap();
    assert_eq!(sharp, [true; 12]);
    let smooth = shaded.values::<bool>(Domain::Face, names::SMOOTH).unwrap();
    assert_eq!(smooth, [true; 6]);
    let world = session.window.state().world();
    let left = *world.get::<Transform>(one).unwrap();
    let expected = Transform::at(Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(left, expected);
}

/// The menus of the objects are found with the keys and in the bar.
#[test]
fn the_keys_of_objects_open_their_menus() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", unusual());
    let two = add_cube(&mut session, "Two", json!({}));
    run(
        &mut session,
        &[("scene.select", json!({ "objects": all([one, two]) }))],
    );
    let window = &mut session.window;
    open_workspace(window, "Modélisation");
    window.hover_at(pos2(700.0, 420.0));
    window.run_steps(2);
    press(window, Modifiers::COMMAND, Key::A);
    click(window, "Tout");
    window.run_steps(2);
    let world = window.state().world();
    assert_eq!(*world.get::<Transform>(one).unwrap(), Transform::default());
    window.hover_at(pos2(700.0, 420.0));
    press(window, Modifiers::COMMAND, Key::M);
    click(window, "Selon X");
    window.run_steps(2);
    let world = window.state().world();
    assert_eq!(world.get::<Transform>(two).unwrap().scale.x, -1.0);
    window.hover_at(pos2(700.0, 420.0));
    press(window, Modifiers::COMMAND, Key::J);
    window.run_steps(2);
    assert!(!window.state().world().is_alive(one));
    click(window, "Objet");
    click(window, "Séparer en objets");
    click(window, "Par parties détachées");
    window.run_steps(2);
    assert_eq!(objects(&session).len(), 2);
}

/// The middle of the mesh of an object, in the world.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `object` - The object.
fn center(session: &Session, object: Entity) -> Vec3 {
    let seen = seen(session, object);
    seen.iter().sum::<Vec3>() / seen.len() as f32
}

/// Puts an object below another one, and leaves it where it is.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `child` - The one that goes below.
/// * `parent` - The other one.
pub fn put_below(session: &mut Session, child: Entity, parent: Entity) {
    let below = json!({ "objects": all([child]), "parent": format!("{parent:?}") });
    run(session, &[("scene.set_parent", below)]);
}

#[test]
fn what_is_below_a_slanted_object_stays() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", json!({ "scale": [3.0, 1.0, 1.0] }));
    let two = add_cube(&mut session, "Two", json!({}));
    put_below(&mut session, two, one);
    let turn = json!({
        "objects": all([two]), "axis": [0.0, 1.0, 0.0], "angle": 45.0,
    });
    run(&mut session, &[("scene.turn", turn)]);
    let three = add_cube(
        &mut session,
        "Three",
        json!({ "translation": [0.0, 4.0, 2.0] }),
    );
    put_below(&mut session, three, one);
    let before = center(&session, three);
    let join = json!({ "objects": all([one, one, two]) });
    run(&mut session, &[("mesh.join", join)]);
    run(
        &mut session,
        &[("scene.select", json!({ "objects": all([three]) }))],
    );
    let world = session.window.state().world();
    assert_eq!(world.get::<ChildOf>(three).unwrap().0, two);
    assert!(center(&session, three).distance(before) < 1e-3);
    assert_eq!(mesh(&session, two).count(Domain::Vertex), 16);
}

#[test]
fn objects_with_the_same_mesh_are_divided_and_joined_alone() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", json!({}));
    let two = add_cube(
        &mut session,
        "Two",
        json!({ "translation": [3.0, 0.0, 0.0] }),
    );
    run(
        &mut session,
        &[
            ("mesh.join", json!({ "objects": all([one, two]) })),
            ("scene.duplicate", json!({ "objects": all([two]) })),
        ],
    );
    let other = objects(&session).into_iter().find(|it| *it != two).unwrap();
    let parts = json!({ "objects": all([two]), "by": "LooseParts" });
    run(&mut session, &[("mesh.separate", parts)]);
    assert_eq!(mesh(&session, two).count(Domain::Vertex), 8);
    assert_eq!(mesh(&session, other).count(Domain::Vertex), 16);
    undo(&mut session.window);

    let both = json!({ "objects": all([two, other]), "by": "LooseParts" });
    run(&mut session, &[("mesh.separate", both)]);
    let known = objects(&session);
    assert_eq!(known.len(), 4);
    assert!(
        known
            .iter()
            .all(|it| mesh(&session, *it).count(Domain::Vertex) == 8)
    );
    undo(&mut session.window);

    let extra = add_cube(&mut session, "Extra", json!({}));
    run(
        &mut session,
        &[("mesh.join", json!({ "objects": all([extra, two]) }))],
    );
    assert_eq!(mesh(&session, two).count(Domain::Vertex), 24);
    assert_eq!(mesh(&session, other).count(Domain::Vertex), 16);
}

#[test]
fn a_new_origin_keeps_the_rotation_and_the_scale() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", unusual());
    let old = *session
        .window
        .state()
        .world()
        .get::<Transform>(one)
        .unwrap();
    let cursor = json!({ "to": "Point", "point": [4.0, 5.0, 6.0] });
    let origin = json!({ "objects": all([one]), "to": "Cursor" });
    run(
        &mut session,
        &[
            ("modeling.place_cursor", cursor),
            ("mesh.set_origin", origin),
        ],
    );
    let new = *session
        .window
        .state()
        .world()
        .get::<Transform>(one)
        .unwrap();
    assert_eq!((new.rotation, new.scale), (old.rotation, old.scale));
    assert_ne!(new.translation, old.translation);
}

/// The order of the selection does not matter, and what has no mesh is left alone.
#[test]
fn every_selected_place_is_applied() {
    let mut session = Session::new();
    let parent = json!({ "translation": [1.0, 2.0, 3.0], "scale": [2.0, 2.0, 2.0] });
    let parent = add_cube(&mut session, "Parent", parent);
    let child = add_cube(
        &mut session,
        "Child",
        json!({ "translation": [5.0, 0.0, 0.0] }),
    );
    put_below(&mut session, child, parent);
    run(
        &mut session,
        &[("scene.add_entity", json!({ "name": "Empty" }))],
    );
    let empty = find(session.window.state().world(), "Empty");
    let before = seen(&session, child);
    let apply = json!({ "objects": all([empty, child, parent]) });
    run(&mut session, &[("mesh.apply_place", apply)]);
    let world = session.window.state().world();
    for object in [parent, child] {
        let left = *world.get::<Transform>(object).unwrap();
        assert_eq!(left, Transform::default());
    }
    assert_same(&seen(&session, child), &before);
    let alone = json!([{ "action": "mesh.join", "settings": { "objects": all([child, empty]) } }]);
    session.refused("run_actions", json!({ "label": "Non", "actions": alone }));
}

#[test]
fn a_modifier_that_fails_does_nothing_once_converted() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", json!({}));
    let add = |kind| {
        let settings = json!({ "object": format!("{one:?}"), "kind": kind });
        ("modifier.add", settings)
    };
    run(
        &mut session,
        &[add("modifier.boolean"), add("modifier.subdivision")],
    );
    run(
        &mut session,
        &[("mesh.convert", json!({ "objects": all([one]) }))],
    );
    assert!(modifiers_of(session.window.state().world(), one).is_empty());
    assert_eq!(mesh(&session, one).count(Domain::Face), 24);
}

/// Adds a cube with a copy that has the same mesh. The copy comes last.
///
/// # Arguments
///
/// * `session` - The editor.
fn twins(session: &mut Session) -> [Entity; 2] {
    let one = add_cube(session, "One", json!({}));
    let copy = json!({ "objects": all([one]) });
    run(session, &[("scene.duplicate", copy)]);
    let other = objects(session).into_iter().find(|it| *it != one);
    [one, other.unwrap()]
}

#[test]
fn the_last_object_of_a_shared_mesh_gets_its_origin_on_the_cursor() {
    let mut session = Session::new();
    let [one, copy] = twins(&mut session);
    let moved = json!({ "objects": all([copy]), "by": [9.0, 0.0, 0.0] });
    let cursor = json!({ "to": "Point", "point": [4.0, 5.0, 6.0] });
    let origin = json!({ "objects": all([one, copy]), "to": "Cursor" });
    run(
        &mut session,
        &[
            ("scene.move", moved),
            ("modeling.place_cursor", cursor),
            ("mesh.set_origin", origin),
        ],
    );
    let place = place(&session, copy).translation.into();
    assert_same(&[place], &[Vec3::new(4.0, 5.0, 6.0)]);
}

#[test]
fn a_mesh_in_a_single_piece_stays_shared() {
    let mut session = Session::new();
    let both = twins(&mut session);
    for by in ["LooseParts", "Material"] {
        let parts = json!({ "objects": all([both[0]]), "by": by });
        run(&mut session, &[("mesh.separate", parts)]);
        assert_eq!(objects(&session).len(), 2);
        let world = session.window.state().world();
        let path = |object| world.get::<EditableMesh>(object).unwrap().path.clone();
        assert_eq!(path(both[0]), path(both[1]), "{by}");
    }
}

/// The sharp edges leave the shared mesh, so each object needs the modifier that finds them.
#[test]
fn every_object_of_a_shared_mesh_is_smoothed_by_angle() {
    const MODIFIER: &str = "modifier.smooth_by_angle";
    let mut session = Session::new();
    let both = twins(&mut session);
    let with_modifier = |session: &Session| {
        let world = session.window.state().world();
        both.map(|object| {
            let modifiers = modifiers_of(world, object).into_iter();
            let kinds = modifiers.filter(|it| world.save_component(*it, MODIFIER).is_some());
            kinds.count()
        })
    };
    let shade = json!({
        "objects": all([both[0]]), "shading": "SmoothByAngle", "follows_shape": true,
    });
    run(&mut session, &[("mesh.shade_objects", shade)]);
    assert_eq!(with_modifier(&session), [1, 1]);
    finish_tasks(&mut session.window);
    let world = session.window.state().world();
    let drawn = world.resource::<ModifiedMeshes>().unwrap().0[&both[1]].clone();
    let sharp = drawn.mesh.values::<bool>(Domain::Edge, names::SHARP);
    assert_eq!(sharp.unwrap(), [true; 12]);

    let shade = json!({ "objects": all(both), "shading": "Flat" });
    run(&mut session, &[("mesh.shade_objects", shade)]);
    assert_eq!(with_modifier(&session), [0, 0]);
}
