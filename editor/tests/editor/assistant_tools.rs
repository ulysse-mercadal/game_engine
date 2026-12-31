//! What an AI does with the tools of the plugins.

use crate::assistant::{Session, object_with_mesh, run};
use crate::scenes::Copy;
use crate::texture_coordinates::{editor_of, mesh, squares};
use crate::window::*;
use animation_types::{Curve, Curves, Playback, Playhead};
use edit_mesh_types::{Domain, EditableMesh, StoredMesh, names};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::{Vec2, Vec3, vec2};
use light_types::{PointLight, ShadowQuality, Shadows};
use scene_types::{Image, Material, MeshInstance, Name, Transform, Wrap};
use serde_json::{Value, json};
use skeleton_types::{ClipLayer, ClipPlayer};

/// Asks for a single action that must fail. Returns why.
///
/// # Arguments
///
/// * `session` - The AI.
/// * `action` - The id of the action.
/// * `settings` - Its settings.
fn fails(session: &mut Session, action: &str, settings: Value) -> String {
    let actions = json!([{ "action": action, "settings": settings }]);
    session.refused("run_actions", json!({ "label": "Non", "actions": actions }))
}

/// What a component of an object has now.
///
/// # Arguments
///
/// * `session` - The AI.
/// * `object` - The object.
fn player(session: &Session, object: Entity) -> ClipPlayer {
    let world = session.window.state().world();
    world.get::<ClipPlayer>(object).unwrap().clone()
}

/// Those that only move in the list are not checked either.
#[test]
fn an_item_is_changed_whatever_the_others_are() {
    let mut session = Session::new();
    let layer = |clip: &str| ClipLayer {
        clip: clip.to_owned(),
        ..ClipLayer::default()
    };
    let layers = vec![layer("lost"), layer("")];
    let world = session.window.state_mut().world_mut();
    let object = world.spawn((
        Transform::default(),
        ClipPlayer {
            layers,
            ..ClipPlayer::default()
        },
    ));
    let object = object.unwrap();
    session.window.run_steps(2);
    let clips = |clips: [&str; 2], weight: f32| {
        let layers = clips.map(|clip| {
            json!({
                "clip": clip, "weight": weight, "speed": 1.0, "repeats": true,
                "is_added": false, "below": "",
            })
        });
        json!({
            "objects": [format!("{object:?}")], "component": "skeleton.clip_player",
            "values": [{ "layers": layers }],
        })
    };
    let change = |settings| json!([{ "action": "component.set", "settings": settings }]);
    run(&mut session, change(clips(["lost", ""], 0.5)));
    assert_eq!(player(&session, object).layers[1].weight, 0.5);
    run(&mut session, change(clips(["", "lost"], 0.5)));
    assert_eq!(player(&session, object).layers[1].clip, "lost");
    let why = fails(&mut session, "component.set", clips(["wrong", "lost"], 0.5));
    assert!(why.contains("wrong"), "{why}");
    let why = fails(&mut session, "component.set", clips(["", "lost"], 7.0));
    assert!(why.contains('7'), "{why}");
}

#[test]
fn a_part_of_a_structure_leaves_the_rest() {
    let mut session = Session::new();
    let lamp = find(session.window.state().world(), "Lamp");
    let shadows = Shadows {
        is_on: true,
        quality: ShadowQuality::High,
        softness: 0.8,
    };
    let light = PointLight {
        shadows: shadows.clone(),
        ..light_of(&session.window, lamp)
    };
    let world = session.window.state_mut().world_mut();
    world.insert(lamp, light.clone()).unwrap();
    let settings = json!({
        "objects": [format!("{lamp:?}")], "component": "light.point",
        "values": [{ "shadows": { "is_on": false }, "color": [1.0, 0.0, 0.0] }],
    });
    run(
        &mut session,
        json!([{ "action": "component.set", "settings": settings }]),
    );
    let expected = PointLight {
        color: Vec3::X,
        shadows: Shadows {
            is_on: false,
            ..shadows
        },
        ..light
    };
    assert_eq!(light_of(&session.window, lamp), expected);
}

#[test]
fn a_component_becomes_another_variant() {
    let project = Copy::new();
    let mut editor = editor(&project.project());
    let installed = editor.install(vec![Box::new(TestPlugin)], Vec::new());
    installed.expect("the plugin starts");
    let mut session = Session::of(project, window(editor));
    let world = session.window.state_mut().world_mut();
    let object = world.spawn(Shape::default()).unwrap();
    let settings = json!({
        "objects": [format!("{object:?}")], "component": "test.shape",
        "values": [{ "Cube": { "side": 2.0 } }],
    });
    run(
        &mut session,
        json!([{ "action": "component.set", "settings": settings }]),
    );
    let world = session.window.state().world();
    let shape = world.get::<Shape>(object).unwrap().clone();
    assert_eq!(shape, Shape::Cube { side: 2.0 });
}

#[test]
fn what_adds_nothing_is_not_a_change() {
    let mut session = Session::new();
    let lamp = find(session.window.state().world(), "Lamp");
    let object = json!(format!("{lamp:?}"));
    let renamed = json!({ "object": object, "name": "Moon" });
    run(
        &mut session,
        json!([{ "action": "scene.rename", "settings": renamed }]),
    );
    undo(&mut session.window);
    let settings = json!({ "objects": [object], "component": "light.point" });
    run(
        &mut session,
        json!([{ "action": "component.add", "settings": settings }]),
    );
    redo(&mut session.window);
    let world = session.window.state().world();
    assert_eq!(world.get::<Name>(lamp).unwrap().0, "Moon");
}

#[test]
fn the_protocol_does_not_change_during_a_game() {
    let mut session = Session::new();
    session.get("control_game", json!({ "action": "start" }));
    fails(&mut session, "network.create", json!({}));
    let empty = json!({ "text": "" });
    fails(&mut session, "network.write_script", empty.clone());
    session.get("control_game", json!({ "action": "stop" }));
    run(
        &mut session,
        json!([
            { "action": "network.create" },
            { "action": "network.write_script", "settings": empty },
        ]),
    );
}

#[test]
fn a_stroke_that_would_never_end_is_refused() {
    let mut session = Session::new();
    let object = json!(format!("{:?}", object_with_mesh(&session.window)));
    let texture = json!({ "object": object, "slot": "material.color", "size": 32 });
    run(
        &mut session,
        json!([{ "action": "paint.create_texture", "settings": texture }]),
    );
    let points = json!([[0, 0], [1e12, 0]]);
    let far = json!({ "object": object, "radius": 3, "points": points });
    let why = fails(&mut session, "paint.stroke", far);
    assert!(why.contains("trop long"), "{why}");
    let eye = json!({
        "place": [0, 0, 5], "target": [0, 0, 0], "field_of_view": 1.0, "size": [1e6, 1e6],
    });
    let large = json!({ "object": object, "points": [[4, 4]], "eye": eye });
    let why = fails(&mut session, "paint.stroke", large);
    assert!(why.contains("8192"), "{why}");
}

/// Each mark is cheap, but there would be two millions of them.
#[test]
fn a_stroke_with_too_many_marks_is_refused() {
    let mut session = Session::new();
    let object = json!(format!("{:?}", object_with_mesh(&session.window)));
    let texture = json!({ "object": object, "slot": "material.color", "size": 32 });
    run(
        &mut session,
        json!([{ "action": "paint.create_texture", "settings": texture }]),
    );
    let thin = json!({ "object": object, "radius": 0.5, "points": [[0, 0], [2e6, 0]] });
    let why = fails(&mut session, "paint.stroke", thin);
    assert!(why.contains("trop long"), "{why}");
}

/// The image has the roughness, then the metal.
#[test]
fn a_part_that_the_image_does_not_have_is_not_painted() {
    let mut session = Session::new();
    let object = json!(format!("{:?}", object_with_mesh(&session.window)));
    let slot = "material.roughness_metallic";
    let texture = json!({ "object": object, "slot": slot, "size": 32 });
    run(
        &mut session,
        json!([{ "action": "paint.create_texture", "settings": texture }]),
    );
    let part = |part: usize| json!({ "object": object, "slot": slot, "part": part, "value": 0.5, "points": [[4, 4]] });
    let why = fails(&mut session, "paint.stroke", part(2));
    assert!(why.contains("parties"), "{why}");
    run(
        &mut session,
        json!([{ "action": "paint.stroke", "settings": part(1) }]),
    );
}

#[test]
fn keys_go_on_the_objects_that_can_have_them() {
    let mut session = Session::new();
    let lamp = find(session.window.state().world(), "Lamp");
    let crates = find(session.window.state().world(), "Crates");
    let wanted = |object: Entity| {
        json!({
            "object": format!("{object:?}"), "component": "light.point", "property": "range",
        })
    };
    let settings = json!({ "properties": [wanted(crates), wanted(lamp)] });
    let done = run(
        &mut session,
        json!([{ "action": "animation.insert", "settings": settings }]),
    );
    assert!(done.contains("skipped"), "{done}");
    let world = session.window.state().world();
    assert_eq!(world.get::<Curves>(lamp).unwrap().0.len(), 1);
    assert!(world.get::<Curves>(crates).is_none());
    let none = json!({ "properties": [wanted(crates)] });
    let why = fails(&mut session, "animation.insert", none);
    assert!(why.contains("light.point"), "{why}");
}

/// When a curve turns around, the handle of one side goes on the other.
#[test]
fn an_ai_changes_keys_and_curves() {
    let mut session = Session::new();
    let lamp = find(session.window.state().world(), "Lamp");
    let height = json!({ "component": "scene.transform", "property": "translation", "channel": 1 });
    let curve = json!({ "object": format!("{lamp:?}"), "curve": height });
    let with = |keys: Value| {
        let mut curve = curve.clone();
        curve["keys"] = keys;
        json!([curve])
    };
    let bent = json!({ "kind": "Free", "offset": [2.0, 5.0] });
    let straight = json!({ "kind": "Free", "offset": [-1.0, 0.0] });
    let keys = json!([
        { "frame": 0.0, "value": 0.0 },
        { "frame": 10.0, "value": 10.0, "left": straight, "right": bent },
        { "frame": 20.0, "value": 20.0 },
    ]);
    let turn = json!({ "keys": with(json!([0, 1, 2])), "center": [10.0, 0.0], "by": [-1.0, 1.0] });
    run(
        &mut session,
        json!([
            { "action": "animation.set_keys", "settings": { "curves": with(keys) } },
            { "action": "animation.scale_keys", "settings": turn },
        ]),
    );
    let first = |session: &Session| {
        let world = session.window.state().world();
        world.get::<Curves>(lamp).unwrap().0[0].clone()
    };
    let points = |session: &Session| {
        let keys = first(session).keys;
        let points = keys.iter().map(|key| (key.frame, key.value));
        points.collect::<Vec<_>>()
    };
    assert_eq!(points(&session), [(0.0, 20.0), (10.0, 10.0), (20.0, 0.0)]);
    let middle = first(&session).keys[1].clone();
    assert_eq!(middle.left.offset, vec2(-2.0, 5.0));
    assert_eq!(middle.right.offset, vec2(1.0, 0.0));

    let muted = json!({ "curves": [curve], "is_muted": true, "extrapolation": "Linear" });
    run(
        &mut session,
        json!([
            { "action": "animation.change_keys", "settings": {
                "keys": with(json!([2])), "frame": 30.0, "value": 5.0,
            } },
            { "action": "animation.delete_keys", "settings": { "keys": with(json!([0])) } },
            { "action": "animation.move_handle", "settings": {
                "keys": with(json!([0])), "is_right": true, "offset": [3.0, 1.0],
            } },
            { "action": "animation.change_curves", "settings": muted },
            { "action": "animation.add_curve_modifier", "settings": {
                "curves": [curve], "kind": "cycles",
            } },
            { "action": "animation.change_curve_modifier", "settings": {
                "curves": [curve], "modifier": 0, "is_on": false,
            } },
        ]),
    );
    assert_eq!(points(&session), [(10.0, 10.0), (30.0, 5.0)]);
    let changed = first(&session);
    assert_eq!(changed.keys[0].right.offset, vec2(3.0, 1.0));
    assert!(changed.is_muted && !changed.modifiers[0].is_on);
    let gone = json!({ "curves": [curve], "modifier": 0 });
    run(
        &mut session,
        json!([
            { "action": "animation.remove_curve_modifier", "settings": gone },
            { "action": "animation.play", "settings": { "is_playing": false, "frame": 30.0 } },
        ]),
    );
    assert!(first(&session).modifiers.is_empty());
    let all = json!([{ "action": "animation.delete_curves", "settings": { "curves": [curve] } }]);
    run(&mut session, all);
    let world = session.window.state().world();
    assert!(world.get::<Curves>(lamp).is_none());
}

/// Animates the height of the lamp. Returns the lamp and its curve, for other actions.
///
/// # Arguments
///
/// * `session` - The AI.
/// * `frames` - Where the keys are.
fn animate_lamp(session: &mut Session, frames: &[f32]) -> (Entity, Value) {
    let lamp = find(session.window.state().world(), "Lamp");
    let height = json!({ "component": "scene.transform", "property": "translation", "channel": 1 });
    let curve = json!({ "object": format!("{lamp:?}"), "curve": height });
    add_keys(session, &curve, frames);
    (lamp, curve)
}

/// Adds keys to a curve.
///
/// # Arguments
///
/// * `session` - The AI.
/// * `curve` - The curve, for an action.
/// * `frames` - Where the keys go. Each one has its frame as a value.
fn add_keys(session: &mut Session, curve: &Value, frames: &[f32]) {
    let keys = frames.iter().map(|it| json!({ "frame": it, "value": it }));
    let mut curve = curve.clone();
    curve["keys"] = keys.collect();
    let settings = json!({ "curves": [curve] });
    run(
        session,
        json!([{ "action": "animation.set_keys", "settings": settings }]),
    );
}

/// The first curve of an object. `None` if it is not animated.
///
/// # Arguments
///
/// * `session` - The AI.
/// * `object` - The object.
fn first_curve(session: &Session, object: Entity) -> Option<Curve> {
    let world = session.window.state().world();
    Some(world.get::<Curves>(object)?.0[0].clone())
}

/// Whether the game plays the animation of an object.
///
/// # Arguments
///
/// * `session` - The AI.
/// * `object` - The object.
fn has_playback(session: &Session, object: Entity) -> bool {
    let world = session.window.state().world();
    world.get::<Playback>(object).is_some()
}

#[test]
fn only_properties_that_exist_get_keys() {
    let mut session = Session::new();
    let lamp = find(session.window.state().world(), "Lamp");
    let wanted = |property: &str, channel: u32| {
        json!({
            "object": format!("{lamp:?}"), "component": "scene.transform", "property": property,
            "channel": channel,
        })
    };
    for wrong in [wanted("position", 0), wanted("translation", 3)] {
        let settings = json!({ "properties": [wrong] });
        let why = fails(&mut session, "animation.insert", settings);
        assert!(why.contains(wrong["property"].as_str().unwrap()), "{why}");
    }
    let settings = json!({ "properties": [wanted("position", 0), wanted("translation", 1)] });
    let done = run(
        &mut session,
        json!([{ "action": "animation.insert", "settings": settings }]),
    );
    assert!(
        done.contains("skipped") && done.contains("position"),
        "{done}"
    );
    let unknown = json!({ "component": "scene.transform", "property": "position", "channel": 0 });
    let keys = json!([{ "frame": 1.0, "value": 0.0 }]);
    let curve = json!({ "object": format!("{lamp:?}"), "curve": unknown, "keys": keys });
    let why = fails(
        &mut session,
        "animation.set_keys",
        json!({ "curves": [curve] }),
    );
    assert!(why.contains("position"), "{why}");
}

/// Nothing shows the animation in the workspace that is open at first.
#[test]
fn an_ai_plays_an_animation_from_any_workspace() {
    let playhead = |session: &Session| {
        let world = session.window.state().world();
        world.resource::<Playhead>().and_then(|playhead| playhead.0)
    };
    let play = |settings| json!([{ "action": "animation.play", "settings": settings }]);
    let mut session = Session::new();
    animate_lamp(&mut session, &[1.0, 100.0]);
    run(&mut session, play(json!({ "frame": 30.0 })));
    session.window.run_steps(3);
    assert_eq!(playhead(&session), Some(30.0));

    let mut session = Session::new();
    animate_lamp(&mut session, &[1.0, 100.0]);
    run(&mut session, play(json!({ "is_playing": true })));
    session.window.run_steps(5);
    let first = playhead(&session).expect("a frame is shown");
    session.window.run_steps(5);
    assert!(playhead(&session).unwrap() > first);
    run(&mut session, play(json!({ "is_playing": false })));
    session.window.run_steps(2);
    let stopped = playhead(&session);
    session.window.run_steps(5);
    assert_eq!(playhead(&session), stopped);
}

/// The user leaves the workspace, which stops the animation as before.
#[test]
fn an_animation_that_an_ai_plays_stops_when_nobody_sees_it() {
    let mut session = Session::new();
    animate_lamp(&mut session, &[1.0, 100.0]);
    let play = json!({ "is_playing": true });
    run(
        &mut session,
        json!([{ "action": "animation.play", "settings": play }]),
    );
    session.window.run_steps(5);
    open_workspace(&mut session.window, "Scène");
    session.window.run_steps(3);
    open_workspace(&mut session.window, "Animation");
    session.window.run_steps(3);
    let playhead = |session: &Session| {
        let world = session.window.state().world();
        world.resource::<Playhead>().and_then(|playhead| playhead.0)
    };
    let stopped = playhead(&session);
    session.window.run_steps(5);
    assert_eq!(playhead(&session), stopped);
}

/// Leaving the workspace stopped it, so there is something to start.
#[test]
fn an_ai_starts_an_animation_that_the_user_left_while_it_played() {
    let mut session = Session::new();
    animate_lamp(&mut session, &[1.0, 100.0]);
    open_workspace(&mut session.window, "Animation");
    press(&mut session.window, Modifiers::NONE, Key::Space);
    open_workspace(&mut session.window, "Scène");
    session.window.run_steps(3);
    run(
        &mut session,
        json!([{ "action": "animation.play", "settings": {} }]),
    );
    session.window.run_steps(5);
    let playhead = |session: &Session| {
        let world = session.window.state().world();
        world.resource::<Playhead>().and_then(|playhead| playhead.0)
    };
    let first = playhead(&session);
    session.window.run_steps(5);
    assert!(playhead(&session) > first, "it stays at {first:?}");
}

/// The user can open the panel in any workspace.
#[test]
fn an_ai_stops_an_animation_that_plays_in_another_workspace() {
    let mut session = Session::new();
    animate_lamp(&mut session, &[1.0, 100.0]);
    let window = &mut session.window;
    click(window, "Panneaux");
    click(window, "Timeline");
    click(window, "Lire l'animation");
    let playhead = |session: &Session| {
        let world = session.window.state().world();
        world.resource::<Playhead>().and_then(|playhead| playhead.0)
    };
    let first = playhead(&session);
    session.window.run_steps(5);
    assert!(playhead(&session) > first, "it stays at {first:?}");
    let workspace = workspace_name(&session.window);
    run(
        &mut session,
        json!([{ "action": "animation.play", "settings": {} }]),
    );
    session.window.run_steps(3);
    let stopped = playhead(&session);
    session.window.run_steps(5);
    assert_eq!(playhead(&session), stopped, "it still plays");
    assert_eq!(workspace_name(&session.window), workspace);
}

/// Nothing is drawn between the two.
#[test]
fn an_ai_that_plays_an_animation_twice_at_once_stops_it() {
    let mut session = Session::new();
    animate_lamp(&mut session, &[1.0, 100.0]);
    let play = json!({ "action": "animation.play", "settings": {} });
    run(&mut session, json!([play, play]));
    session.window.run_steps(3);
    let playhead = |session: &Session| {
        let world = session.window.state().world();
        world.resource::<Playhead>().and_then(|playhead| playhead.0)
    };
    let first = playhead(&session);
    session.window.run_steps(5);
    assert_eq!(playhead(&session), first);
}

#[test]
fn a_modifier_that_does_not_exist_is_not_added() {
    let mut session = Session::new();
    let (lamp, curve) = animate_lamp(&mut session, &[1.0, 10.0]);
    let settings = json!({ "curves": [curve], "kind": "cycle" });
    let why = fails(&mut session, "animation.add_curve_modifier", settings);
    assert!(why.contains("cycle"), "{why}");
    let curve = first_curve(&session, lamp).expect("it is animated");
    assert!(curve.modifiers.is_empty());
}

#[test]
fn a_playback_that_was_removed_does_not_come_back() {
    let mut session = Session::new();
    let (lamp, curve) = animate_lamp(&mut session, &[1.0, 10.0]);
    assert!(has_playback(&session, lamp));
    let world = session.window.state_mut().world_mut();
    world.remove::<Playback>(lamp);
    let settings = json!({ "curves": [curve], "is_muted": true });
    run(
        &mut session,
        json!([{ "action": "animation.change_curves", "settings": settings }]),
    );
    assert!(first_curve(&session, lamp).unwrap().is_muted);
    assert!(!has_playback(&session, lamp));
}

#[test]
fn an_object_without_keys_is_not_animated_anymore() {
    let mut session = Session::new();
    let (lamp, _) = animate_lamp(&mut session, &[1.0, 10.0]);
    run(
        &mut session,
        json!([{ "action": "animation.delete_keys", "settings": {} }]),
    );
    assert_eq!(first_curve(&session, lamp), None);
    assert!(!has_playback(&session, lamp));
    undo(&mut session.window);
    assert_eq!(first_curve(&session, lamp).unwrap().keys.len(), 2);
    assert!(has_playback(&session, lamp));
}

/// No panel follows the undo, since none shows the keys.
#[test]
fn a_selected_key_that_is_gone_does_not_move() {
    let mut session = Session::new();
    let (lamp, curve) = animate_lamp(&mut session, &[1.0, 10.0]);
    add_keys(&mut session, &curve, &[20.0]);
    undo(&mut session.window);
    assert_eq!(first_curve(&session, lamp).unwrap().keys.len(), 2);
    let settings = json!({ "is_right": true, "offset": [3.0, 1.0] });
    let why = fails(&mut session, "animation.move_handle", settings);
    assert!(why.contains("Aucune clé sélectionnée"), "{why}");
}

#[test]
fn the_other_keys_stay_selected_when_a_handle_moves() {
    let mut session = Session::new();
    let (lamp, mut curve) = animate_lamp(&mut session, &[1.0, 10.0, 20.0]);
    curve["keys"] = json!([1]);
    let pull = json!({ "keys": [curve], "is_right": true, "offset": [3.0, 1.0] });
    run(
        &mut session,
        json!([
            { "action": "animation.move_handle", "settings": pull },
            { "action": "animation.change_keys", "settings": { "value": 5.0 } },
        ]),
    );
    let curve = first_curve(&session, lamp).expect("it is animated");
    let values: Vec<_> = curve.keys.iter().map(|key| key.value).collect();
    assert_eq!(values, [5.0, 5.0, 5.0]);
}

#[test]
fn an_ai_moves_texture_coordinates() {
    let project = Copy::new();
    let (editor, object) = editor_of(&project.project(), squares());
    let mut session = Session::of(project, window(editor));
    let places = |session: &Session| {
        let mesh = mesh(&session.window);
        mesh.values::<Vec2>(Domain::Corner, names::UV)
            .unwrap()
            .to_vec()
    };
    let before = places(&session);
    let object = json!(format!("{object:?}"));
    let whole = json!({ "object": object, "from": "Everything" });
    let read = run(
        &mut session,
        json!([
            { "action": "uv.select", "settings": whole },
            { "action": "uv.move", "settings": { "object": object, "by": [0.5, 0.0] } },
            { "action": "uv.edit", "settings": { "object": object, "change": "Pin" } },
            { "action": "uv.read", "settings": { "object": object } },
        ]),
    );
    assert!(read.contains("\"pinned\":[0,1"), "{read}");
    let moved = before.iter().map(|place| *place + vec2(0.5, 0.0));
    assert_eq!(places(&session), moved.collect::<Vec<_>>());

    let flat =
        json!({ "object": object, "points": [0, 1], "places": [[0.25, 0.25], [0.75, 0.25]] });
    run(
        &mut session,
        json!([{ "action": "uv.move", "settings": flat }]),
    );
    assert!(places(&session).contains(&vec2(0.75, 0.25)));
    let short = json!({ "object": object, "points": [0, 1], "places": [[0.0, 0.0]] });
    fails(&mut session, "uv.move", short);
    let far = json!({ "object": object, "points": [100_000] });
    fails(&mut session, "uv.select", far.clone());
    fails(&mut session, "uv.move", far);
    run(
        &mut session,
        json!([{ "action": "uv.select", "settings": { "object": object } }]),
    );
    fails(
        &mut session,
        "uv.move",
        json!({ "object": object, "by": [1.0, 0.0] }),
    );
    for _ in 0..3 {
        undo(&mut session.window);
    }
    assert_eq!(places(&session), before);
}

#[test]
fn an_ai_gives_materials_and_images() {
    let mut session = Session::new();
    let object = object_with_mesh(&session.window);
    let name = json!(format!("{object:?}"));
    let slot = "material.color";
    let made = run(
        &mut session,
        json!([
            { "action": "material.create", "settings": { "object": name } },
            { "action": "material.create_image", "settings": {
                "material": "$1.answer", "slot": slot, "size": 16,
            } },
            { "action": "material.change_image", "settings": {
                "image": "$2.answer", "borders": "Mirrored",
            } },
            { "action": "material.set_image", "settings": { "material": "$1.answer", "slot": slot } },
            { "action": "material.set_image", "settings": {
                "material": "$1.answer", "slot": slot, "image": "$2.answer",
            } },
        ]),
    );
    let path = {
        let world = session.window.state().world();
        world.get::<MeshInstance>(object).unwrap().material.clone()
    };
    assert!(made.contains(&path), "{made}");
    {
        let assets = session.window.state().world().resource::<Assets>().unwrap();
        let image = assets.get::<Material>(&path).unwrap().images.color.clone();
        let image = assets.get::<Image>(&image.unwrap()).unwrap();
        assert_eq!(image.wrap, [Wrap::Mirror; 2]);
    }
    run(
        &mut session,
        json!([{ "action": "material.choose", "settings": { "object": name, "material": "" } }]),
    );
    let world = session.window.state().world();
    assert_ne!(world.get::<MeshInstance>(object).unwrap().material, path);

    for image in [
        "models/crates.glb/Image",
        "../far.png",
        "/tmp/far.png",
        "notes.txt",
    ] {
        let kept = json!({ "image": image, "is_smooth": false });
        let why = fails(&mut session, "material.change_image", kept);
        assert!(why.contains("n’est pas une image du projet"), "{why}");
        let given = json!({ "material": path, "slot": slot, "image": image });
        let why = fails(&mut session, "material.set_image", given);
        assert!(why.contains("n’est pas une image du projet"), "{why}");
    }
}

#[test]
fn an_ai_gives_a_material_to_a_part_of_a_mesh() {
    let mut session = Session::new();
    run(
        &mut session,
        json!([
            { "action": "mesh.add", "settings": { "kind": "mesh.add_cube", "name": "Tower" } },
            { "action": "mesh.select", "settings": {
                "object": "$1", "parts": "Faces", "facing": [0, 1, 0],
            } },
            { "action": "material.add_part", "settings": { "object": "$1" } },
            { "action": "material.add_part", "settings": { "object": "$1" } },
            { "action": "material.give", "settings": { "object": "$1", "part": 1 } },
        ]),
    );
    let parts = |session: &Session| {
        let world = session.window.state().world();
        let tower = find(world, "Tower");
        let assets = world.resource::<Assets>().unwrap();
        let path = &world.get::<EditableMesh>(tower).unwrap().path;
        let mesh = &assets.get::<StoredMesh>(path).unwrap().0;
        let given = mesh.values::<i32>(Domain::Face, names::MATERIAL).unwrap();
        (
            mesh.materials().len(),
            given.iter().filter(|part| **part == 1).count(),
        )
    };
    let (count, given) = parts(&session);
    assert_eq!(given, 1);
    let tower = find(session.window.state().world(), "Tower");
    let first = json!({ "object": format!("{tower:?}"), "part": 0 });
    run(
        &mut session,
        json!([{ "action": "material.remove_part", "settings": first }]),
    );
    assert_eq!(parts(&session).0, count - 1);
}

/// How far an AI moves things around is not how far the user does.
#[test]
fn the_settings_of_an_ai_are_not_kept_for_the_user() {
    let mut session = Session::new();
    open_workspace(&mut session.window, "Modélisation");
    let spread = json!({ "spread": { "radius": 3.0, "follows_edges": false } });
    run(
        &mut session,
        json!([
            { "action": "mesh.add", "settings": { "kind": "mesh.add_cube" } },
            { "action": "mesh.set_mode", "settings": { "object": "$1" } },
            { "action": "mesh.operate", "settings": {
                "object": "$1", "kind": "mesh.move", "settings": spread,
            } },
        ]),
    );
    session.window.run_steps(3);
    let window = &session.window;
    let button = window.get_by_role_and_label(Role::ComboBox, "Influence");
    assert_eq!(button.value().unwrap_or_default(), "");
}

#[test]
fn an_ai_checks_a_mesh() {
    let mut session = Session::new();
    let check =
        |kind: &str, settings: Value| json!({ "object": "$1", "kind": kind, "settings": settings });
    let hanging = check("check.overhangs", json!({ "angle": 30.0 }));
    let folds = check("check.sharp_edges", json!({ "angle": 80.0 }));
    let answers = run(
        &mut session,
        json!([
            { "action": "mesh.add", "settings": { "kind": "mesh.add_cube" } },
            { "action": "mesh.check", "settings": hanging },
            { "action": "mesh.check", "settings": folds },
        ]),
    );
    for expected in [
        "\"count\":1",
        "\"elements\":\"faces\"",
        "\"count\":12",
        "\"elements\":\"edges\"",
        "\"version\":",
    ] {
        assert!(answers.contains(expected), "{expected} {answers}");
    }
    let shown = json!({ "kind": "check.sharp_edges", "settings": { "angle": 30.0 } });
    run(
        &mut session,
        json!([
            { "action": "modeling.show_check", "settings": shown },
            { "action": "modeling.show_check", "settings": {} },
        ]),
    );
    let settings = json!({ "kind": "check.group_weights", "settings": { "group": "Arm" } });
    fails(&mut session, "mesh.check", settings);
    let why = fails(&mut session, "mesh.check", json!({ "kind": "check.moon" }));
    assert!(why.contains("check.moon"), "{why}");
}

/// A modifier only gets a group that a mesh has.
#[test]
fn a_group_of_vertices_is_one_that_exists() {
    let mut session = Session::new();
    let assign = json!({
        "object": "$1", "kind": "mesh.assign_group", "settings": { "name": "Leg" },
    });
    let mask = |group: &str| {
        json!({
            "object": "$1", "kind": "modifier.mask", "settings": { "group": group },
        })
    };
    let made = json!([
        { "action": "mesh.add", "settings": { "kind": "mesh.add_cube", "name": "Body" } },
        { "action": "mesh.select", "settings": { "object": "$1", "parts": "Vertices" } },
        { "action": "mesh.operate", "settings": assign },
        { "action": "modifier.add", "settings": mask("Leg") },
        { "action": "modifier.add", "settings": mask("") },
    ]);
    run(&mut session, made);
    let body = find(session.window.state().world(), "Body");
    let mut wrong = mask("Arm");
    wrong["object"] = json!(format!("{body:?}"));
    let why = fails(&mut session, "modifier.add", wrong);
    assert!(why.contains("Leg"), "{why}");
}
