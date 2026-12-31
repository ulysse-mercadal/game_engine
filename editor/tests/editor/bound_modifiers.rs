//! The modifiers that follow other objects from where these were at some point.

use crate::assistant::Session;
use crate::object_tools::{add_cube, all, mesh, objects, place, put_below, run};
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::ui_kit::tr;
use engine_api::Tasks;
use engine_api::ecs::{ChildOf, Entity};
use glam::Vec3;
use modeling_types::{ModifiedMeshes, modifiers_of};
use serde_json::{Value, json};
use std::sync::Arc;
use vertex_points_types::VertexPoint;

/// The mesh of an object, once its modifiers are applied.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `object` - The object.
fn shown(session: &mut Session, object: Entity) -> Arc<EditMesh> {
    for _ in 0..4 {
        session.window.run_steps(1);
        let world = session.window.state().world();
        world.resource::<Tasks>().unwrap().wait();
    }
    session.window.run_steps(2);
    let world = session.window.state().world();
    let meshes = world.resource::<ModifiedMeshes>().unwrap();
    let modified = &meshes.0[&object];
    assert!(modified.errors.is_empty(), "{:?}", modified.errors);
    modified.mesh.clone()
}

/// The size of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn size(mesh: &EditMesh) -> Vec3 {
    let points = mesh.positions().iter().copied();
    let high = points.clone().reduce(Vec3::max).unwrap();
    high - points.reduce(Vec3::min).unwrap()
}

/// Gives a modifier that follows an object to another one, and returns it.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `object` - What gets it.
/// * `kind` - The modifier.
/// * `settings` - Its settings.
fn add(session: &mut Session, object: Entity, kind: &str, settings: Value) -> Entity {
    let settings = json!({ "object": format!("{object:?}"), "kind": kind, "settings": settings });
    run(session, &[("modifier.add", settings)]);
    let world = session.window.state().world();
    *modifiers_of(world, object).last().unwrap()
}

/// Binds a modifier, or takes it back.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `modifier` - The modifier.
/// * `is_bound` - Whether it is bound.
fn bind(session: &mut Session, modifier: Entity, is_bound: bool) {
    let settings = json!({ "modifier": format!("{modifier:?}"), "is_bound": is_bound });
    run(session, &[("modifier.bind", settings)]);
}

/// Changes the size of an object.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `object` - The object.
/// * `scale` - Its new scale.
fn scale(session: &mut Session, object: Entity, scale: [f32; 3]) {
    let transform = json!({
        "objects": all([object]), "component": "scene.transform", "values": [{ "scale": scale }],
    });
    run(session, &[("component.set", transform)]);
}

#[test]
fn a_hook_pulls_the_selected_vertices() {
    let mut session = Session::new();
    let turned = json!({ "translation": [3.0, 0.0, 0.0], "scale": [2.0, 2.0, 2.0] });
    let cube = add_cube(&mut session, "One", turned);
    let object = format!("{cube:?}");
    let up = json!({ "object": object, "parts": "Faces", "facing": [0, 1, 0] });
    let hook = json!({ "object": object });
    run(&mut session, &[("mesh.select", up), ("hook.add", hook)]);
    let world = session.window.state().world();
    let hook = find(world, tr("Hook"));
    assert_eq!(modifiers_of(world, cube).len(), 1);
    assert_eq!(size(&shown(&mut session, cube)), Vec3::ONE);
    let start = place(&session, hook).translation;
    assert!(start.x == 3.0 && start.y > 0.5, "{start}");

    let up = json!({ "objects": all([hook]), "by": [0.0, 1.0, 0.0] });
    run(&mut session, &[("scene.move", up)]);
    let pulled = size(&shown(&mut session, cube));
    assert!(pulled.distance(Vec3::new(1.0, 1.5, 1.0)) < 1e-4, "{pulled}");
    undo(&mut session.window);
    undo(&mut session.window);
    let world = session.window.state().world();
    assert!(modifiers_of(world, cube).is_empty() && !world.is_alive(hook));
    let nothing = json!({ "object": object, "parts": "Faces", "elements": [] });
    run(&mut session, &[("mesh.select", nothing)]);
    let again = json!([{ "action": "hook.add", "settings": { "object": object } }]);
    session.refused("run_actions", json!({ "label": "Non", "actions": again }));
}

#[test]
fn choosing_another_object_hooks_to_it_at_once() {
    let mut session = Session::new();
    let cube = add_cube(&mut session, "One", json!({}));
    let one = add_cube(
        &mut session,
        "Two",
        json!({ "translation": [5.0, 0.0, 0.0] }),
    );
    let other = add_cube(
        &mut session,
        "Three",
        json!({ "translation": [0.0, 9.0, 0.0] }),
    );
    let hook = json!({ "object": format!("{one:?}") });
    let hook = add(&mut session, cube, "modifier.hook", hook);
    scale(&mut session, one, [2.0, 2.0, 2.0]);
    let shape = shown(&mut session, cube);
    assert!(size(&shape).distance(Vec3::splat(2.0)) < 1e-4);
    let settings = json!({ "object": format!("{other:?}") });
    let set = json!({ "modifier": format!("{hook:?}"), "settings": settings });
    run(&mut session, &[("modifier.set", set)]);
    assert!(size(&shown(&mut session, cube)).distance(Vec3::ONE) < 1e-4);
    scale(&mut session, other, [1.0, 3.0, 1.0]);
    let shape = size(&shown(&mut session, cube));
    assert!(shape.distance(Vec3::new(1.0, 3.0, 1.0)) < 1e-4, "{shape}");
}

#[test]
fn objects_follow_the_cage_around_them() {
    let mut session = Session::new();
    let one = add_cube(&mut session, "One", json!({}));
    let two = add_cube(
        &mut session,
        "Two",
        json!({ "translation": [4.0, 0.0, 0.0] }),
    );
    let cage = json!({ "objects": all([one, two]), "columns": 2, "rows": 2, "layers": 2 });
    run(&mut session, &[("lattice.add_cage", cage)]);
    let cage = find(session.window.state().world(), "Cage");
    assert_eq!(shown(&mut session, cage).count(Domain::Edge), 12);
    let large = place(&session, cage).matrix3.x_axis.x;
    assert!((large - 5.0).abs() < 1e-4, "{large}");
    for object in [one, two] {
        assert!(size(&shown(&mut session, object)).distance(Vec3::ONE) < 1e-4);
    }
    let object = format!("{cage:?}");
    let all_points = json!({ "object": object, "parts": "Vertices" });
    let taller = json!({
        "object": object, "kind": "mesh.resize",
        "settings": { "factors": [1.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 1.0] },
    });
    run(
        &mut session,
        &[("mesh.select", all_points), ("mesh.operate", taller)],
    );
    for object in [one, two] {
        let size = size(&shown(&mut session, object));
        assert!(size.y > 1.4 && (size.x - 1.0).abs() < 1e-4, "{size}");
    }
}

#[test]
fn a_mesh_follows_what_it_is_bound_to() {
    for (kind, field) in [
        ("modifier.mesh_deform", "cage"),
        ("modifier.surface_deform", "object"),
    ] {
        let mut session = Session::new();
        let small = add_cube(&mut session, "Small", json!({}));
        let large = add_cube(&mut session, "Large", json!({ "scale": [2.0, 2.0, 2.0] }));
        let modifier = add(
            &mut session,
            small,
            kind,
            json!({ field: format!("{large:?}") }),
        );
        scale(&mut session, large, [2.0, 6.0, 2.0]);
        assert_eq!(size(&shown(&mut session, small)), Vec3::ONE);
        scale(&mut session, large, [2.0, 2.0, 2.0]);
        bind(&mut session, modifier, true);
        assert!(size(&shown(&mut session, small)).distance(Vec3::ONE) < 1e-3);
        scale(&mut session, large, [2.0, 6.0, 2.0]);
        let taller = size(&shown(&mut session, small)).y;
        assert!(taller > 2.5, "{kind} {taller}");
        bind(&mut session, modifier, false);
        assert_eq!(size(&shown(&mut session, small)), Vec3::ONE);
    }
}

#[test]
fn bones_bend_a_mesh_among_its_modifiers() {
    let mut session = Session::new();
    let cube = add_cube(&mut session, "One", json!({}));
    run(
        &mut session,
        &[("scene.add_entity", json!({ "name": "Rig" }))],
    );
    let rig = find(session.window.state().world(), "Rig");
    let settings = json!({ "skeleton": format!("{rig:?}"), "uses": "Distance", "reach": 10.0 });
    let modifier = add(&mut session, cube, "modifier.armature", settings);
    let bind_it = json!({ "modifier": format!("{modifier:?}") });
    let bind_it = json!([{ "action": "modifier.bind", "settings": bind_it }]);
    let without = json!({ "label": "Non", "actions": bind_it });
    let why = session.refused("run_actions", without);
    assert!(why.contains(tr("There is no bone in this object")), "{why}");

    let bone = json!({
        "objects": all([rig]), "component": "skeleton.bone", "value": { "name": "hip" },
    });
    run(&mut session, &[("component.add", bone)]);
    bind(&mut session, modifier, true);
    assert_eq!(size(&shown(&mut session, cube)), Vec3::ONE);
    scale(&mut session, rig, [1.0, 2.0, 1.0]);
    let bent = size(&shown(&mut session, cube));
    assert!(bent.distance(Vec3::new(1.0, 2.0, 1.0)) < 1e-4, "{bent}");
    let world = session.window.state().world();
    assert_eq!(world.sources::<ChildOf>(cube).len(), 1);
}

#[test]
fn an_object_stays_on_the_vertex_that_it_is_attached_to() {
    let mut session = Session::new();
    let cube = add_cube(
        &mut session,
        "One",
        json!({ "translation": [2.0, 0.0, 0.0] }),
    );
    let hat = add_cube(
        &mut session,
        "Hat",
        json!({ "translation": [0.0, 5.0, 0.0] }),
    );
    let attach = json!({
        "mesh": format!("{cube:?}"), "objects": all([hat]), "vertices": [0],
    });
    run(&mut session, &[("mesh.attach_objects", attach)]);
    let start = place(&session, hat).translation;
    assert!(start.abs_diff_eq(glam::Vec3A::Y * 5.0, 1e-4), "{start}");
    let settings = json!({ "kind": "Bend", "factor": 1.0 });
    let old = shown(&mut session, cube).position(0);
    add(&mut session, cube, "modifier.deform", settings);
    let moved = shown(&mut session, cube).position(0) - old;
    session.window.run_steps(2);
    let now = place(&session, hat).translation;
    assert!(moved.length() > 0.1);
    assert!(
        (now - start).abs_diff_eq(moved.into(), 1e-4),
        "{now} {moved}"
    );
}

/// The vertices of an object as they are shown, in the world.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `object` - The object.
fn seen(session: &mut Session, object: Entity) -> Vec<Vec3> {
    let mesh = shown(session, object);
    let place = place(session, object);
    let vertices = mesh.positions().iter();
    vertices.map(|it| place.transform_point3(*it)).collect()
}

/// Checks that vertices are at the same places.
///
/// # Arguments
///
/// * `some` - The vertices.
/// * `others` - Where they have to be.
fn assert_same(some: &[Vec3], others: &[Vec3]) {
    assert_eq!(some.len(), others.len());
    for (one, other) in some.iter().zip(others) {
        assert!(one.distance(*other) < 2e-2, "{one} {other}");
    }
}

/// An object that follows another one, that moved since.
///
/// # Arguments
///
/// * `session` - The editor.
/// * `kind` - The modifier.
/// * `field` - The setting with the other object.
fn follower(session: &mut Session, kind: &str, field: &str) -> Entity {
    let turned = json!({
        "translation": [3.0, 1.0, 0.0], "rotation": [0.0, 0.0, 0.6, 0.8], "scale": [2.0, 2.0, 2.0],
    });
    let small = add_cube(session, "Small", turned);
    let around = json!({ "translation": [3.0, 1.0, 0.0], "scale": [4.0, 4.0, 4.0] });
    let large = add_cube(session, "Large", around);
    let modifier = add(session, small, kind, json!({ field: format!("{large:?}") }));
    bind(session, modifier, true);
    scale(session, large, [4.0, 7.0, 3.0]);
    small
}

#[test]
fn a_bound_mesh_stays_where_it_is_when_its_place_or_its_origin_changes() {
    for (kind, field) in [
        ("modifier.hook", "object"),
        ("modifier.mesh_deform", "cage"),
        ("modifier.surface_deform", "object"),
    ] {
        let mut session = Session::new();
        let small = follower(&mut session, kind, field);
        let before = seen(&mut session, small);
        let applied = json!({
            "objects": all([small]), "position": true, "rotation": true, "scale": true,
        });
        run(&mut session, &[("mesh.apply_place", applied)]);
        assert_same(&seen(&mut session, small), &before);
        let cursor = json!({ "to": "Point", "point": [3.5, 1.0, 0.5] });
        let origin = json!({ "objects": all([small]), "to": "Cursor" });
        run(
            &mut session,
            &[
                ("modeling.place_cursor", cursor),
                ("mesh.set_origin", origin),
            ],
        );
        assert_same(&seen(&mut session, small), &before);
    }
}

#[test]
fn the_copy_of_a_bound_mesh_is_bound_too() {
    let mut session = Session::new();
    let small = follower(&mut session, "modifier.mesh_deform", "cage");
    let before = seen(&mut session, small);
    let known = objects(&session);
    let copy = json!({ "objects": all([small]) });
    run(&mut session, &[("scene.duplicate", copy)]);
    let new = objects(&session).into_iter().find(|it| !known.contains(it));
    assert_same(&seen(&mut session, new.unwrap()), &before);
}

#[test]
fn a_bound_mesh_can_be_in_a_mirrored_object() {
    let mut session = Session::new();
    let group = json!({
"name": "Group" });
    run(&mut session, &[("scene.add_entity", group)]);
    let group = find(session.window.state().world(), "Group");
    scale(&mut session, group, [-2.0, 1.0, 1.0]);
    let small = add_cube(&mut session, "Small", json!({}));
    put_below(&mut session, small, group);
    let large = add_cube(&mut session, "Large", json!({ "scale": [9.0, 9.0, 9.0] }));
    let before = seen(&mut session, small);
    let target = json!({ "cage": format!("{large:?}") });
    let modifier = add(&mut session, small, "modifier.mesh_deform", target);
    bind(&mut session, modifier, true);
    let up = json!({ "objects": all([large]), "by": [0.0, 1.0, 0.0] });
    run(&mut session, &[("scene.move", up)]);
    let expected: Vec<_> = before.iter().map(|it| *it + Vec3::Y).collect();
    assert_same(&seen(&mut session, small), &expected);
}

#[test]
fn an_object_stays_on_its_vertex_when_meshes_are_joined() {
    let mut session = Session::new();
    let one = add_cube(
        &mut session,
        "One",
        json!({ "translation": [5.0, 0.0, 0.0] }),
    );
    let two = add_cube(&mut session, "Two", json!({}));
    let hat = add_cube(
        &mut session,
        "Hat",
        json!({ "translation": [0.0, 5.0, 0.0] }),
    );
    let attach = json!({ "mesh": format!("{one:?}"), "objects": all([hat]), "vertices": [3] });
    run(&mut session, &[("mesh.attach_objects", attach)]);
    let start = place(&session, hat).translation;
    run(
        &mut session,
        &[("mesh.join", json!({ "objects": all([one, two]) }))],
    );
    shown(&mut session, two);
    let now = place(&session, hat).translation;
    assert!(now.abs_diff_eq(start, 1e-4), "{now} {start}");
}

#[test]
fn an_object_stays_on_its_vertex_when_its_mesh_is_divided() {
    let mut session = Session::new();
    let far = json!({ "translation": [5.0, 0.0, 0.0] });
    let one = add_cube(&mut session, "One", far);
    let two = add_cube(&mut session, "Two", json!({}));
    let hat = add_cube(&mut session, "Hat", json!({}));
    let both = json!({ "objects": all([one, two]) });
    run(&mut session, &[("mesh.join", both)]);
    shown(&mut session, two);
    let attach = json!({ "mesh": format!("{two:?}"), "objects": all([hat]), "vertices": [8] });
    run(&mut session, &[("mesh.attach_objects", attach)]);
    shown(&mut session, two);
    let point = |session: &Session| {
        let world = session.window.state().world();
        let points = world.query::<(Entity, &VertexPoint, &ChildOf)>();
        let mut points = points.iter();
        let (point, vertices, parent) = points.next().unwrap();
        (point, vertices.vertices.clone(), parent.0)
    };
    let (entity, _, _) = point(&session);
    let start = place(&session, entity).translation;
    assert_eq!(point(&session), (entity, vec![8], two));

    let known = objects(&session);
    let parts = json!({ "objects": all([two]), "by": "LooseParts" });
    run(&mut session, &[("mesh.separate", parts)]);
    let new = objects(&session).into_iter().find(|it| !known.contains(it));
    let new = new.unwrap();
    shown(&mut session, new);
    assert_eq!(point(&session), (entity, vec![0], new));
    let now = place(&session, entity).translation;
    assert!(now.abs_diff_eq(start, 1e-4), "{now} {start}");
}

#[test]
fn an_object_on_vertices_that_are_divided_stays_where_it_is() {
    let mut session = Session::new();
    let far = json!({ "translation": [5.0, 0.0, 0.0] });
    let one = add_cube(&mut session, "One", far);
    let two = add_cube(&mut session, "Two", json!({}));
    let hat = add_cube(&mut session, "Hat", json!({}));
    let both = json!({ "objects": all([one, two]) });
    run(&mut session, &[("mesh.join", both)]);
    shown(&mut session, two);
    let vertices = [0, 1, 8];
    let attach = json!({ "mesh": format!("{two:?}"), "objects": all([hat]), "vertices": vertices });
    run(&mut session, &[("mesh.attach_objects", attach)]);
    shown(&mut session, two);
    let start = place(&session, hat);
    let parts = json!({ "objects": all([two]), "by": "LooseParts" });
    run(&mut session, &[("mesh.separate", parts)]);
    shown(&mut session, two);
    let now = place(&session, hat);
    assert!(now.abs_diff_eq(start, 1e-4), "{now} {start}");
    let world = session.window.state().world();
    assert_eq!(world.query::<&VertexPoint>().iter().count(), 0);
}

#[test]
fn what_a_mesh_is_in_cannot_be_attached_to_it() {
    let mut session = Session::new();
    let group = add_cube(&mut session, "Group", json!({}));
    let cube = add_cube(&mut session, "One", json!({}));
    put_below(&mut session, cube, group);
    shown(&mut session, cube);
    let attach = json!({ "mesh": format!("{cube:?}"), "objects": all([group]), "vertices": [0] });
    let actions = json!([{ "action": "mesh.attach_objects", "settings": attach }]);
    let why = session.refused("run_actions", json!({ "label": "Non", "actions": actions }));
    assert!(
        why.contains(tr("An object cannot go below itself")),
        "{why}"
    );
    let world = session.window.state().world();
    assert_eq!(world.get::<ChildOf>(cube).unwrap().0, group);
    assert!(world.get::<ChildOf>(group).is_none());
}

#[test]
fn objects_are_attached_to_what_the_modifiers_give() {
    let mut session = Session::new();
    let cube = add_cube(&mut session, "One", json!({}));
    let hat = add_cube(&mut session, "Hat", json!({}));
    add(&mut session, cube, "modifier.bevel", json!({}));
    let shape = shown(&mut session, cube);
    let vertices = json!({ "mesh": format!("{cube:?}"), "objects": all([hat]), "vertices": [99] });
    let actions = json!([{ "action": "mesh.attach_objects", "settings": vertices }]);
    session.refused("run_actions", json!({ "label": "Non", "actions": actions }));
    let attach = json!({ "mesh": format!("{cube:?}"), "objects": all([hat]), "vertices": [0] });
    run(&mut session, &[("mesh.attach_objects", attach)]);
    let world = session.window.state().world();
    let points = world.query::<&VertexPoint>();
    let vertex = points.iter().next().unwrap().vertices[0];
    let corner = mesh(&session, cube).position(0);
    assert!(shape.count(Domain::Vertex) > 8);
    assert!(shape.position(vertex).distance(corner) < 0.3);
}

#[test]
fn the_points_of_a_new_cage_can_be_changed_after() {
    let mut session = Session::new();
    let cube = add_cube(&mut session, "One", json!({}));
    let cage = json!({ "objects": all([cube]) });
    run(&mut session, &[("lattice.add_cage", cage)]);
    let more = json!({ "settings": { "columns": 5 } });
    run(&mut session, &[("mesh.change_last", more)]);
    let cage = find(session.window.state().world(), "Cage");
    assert_eq!(shown(&mut session, cage).count(Domain::Vertex), 5 * 3 * 3);
}
