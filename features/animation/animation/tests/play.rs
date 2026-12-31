//! Animations that change a world.

use animation_types::{
    CONSTANT, Curve, Curves, Easing, Extrapolation, HandleKind, LINEAR, Playback, ShowFrame,
    Target, Timeline,
};
use engine::Engine;
use engine_api::ecs::{Component, Entity};
use engine_api::{SetComponent, apply_safely};
use glam::{EulerRot, Quat, Vec2, Vec3};
use light_types::PointLight;
use scene_types::Transform;
use std::collections::BTreeSet;
use std::time::Duration;

fn engine() -> Engine {
    let mut engine = Engine::default();
    let plugins = [
        &animation::ENGINE_PLUGIN,
        &easing::ENGINE_PLUGIN,
        &curve_modifiers::ENGINE_PLUGIN,
    ];
    let plugins = plugins.map(|plugin| (plugin.create)());
    engine.install(plugins.into()).expect("the plugins start");
    engine
}

/// Runs one frame of the engine.
///
/// # Arguments
///
/// * `engine` - The engine.
/// * `seconds` - The time that went by.
fn update(engine: &mut Engine, seconds: f32) {
    let failures = engine.update(Duration::from_secs_f32(seconds));
    assert!(failures.is_empty(), "{failures:?}");
}

/// Shows a frame as the editor does.
///
/// # Arguments
///
/// * `engine` - The engine.
/// * `frame` - The frame.
fn show(engine: &mut Engine, frame: f32) {
    let shown = apply_safely(Box::new(ShowFrame(Some(frame))), engine.world_mut());
    assert!(shown.is_ok());
    update(engine, 0.0);
}

/// A number to animate.
///
/// # Arguments
///
/// * `component` - The id of the component.
/// * `property` - The path of the field.
/// * `channel` - Which number of the field.
fn target(component: &str, property: &str, channel: u32) -> Target {
    Target {
        component: component.to_owned(),
        property: property.to_owned(),
        channel,
    }
}

/// Goes from 0 to 10 along X in 10 frames.
fn slide() -> Curve {
    let mut curve = Curve::new(target(Transform::ID, "translation", 0));
    curve.insert(0.0, 0.0);
    curve.insert(10.0, 10.0);
    curve
}

/// Adds a light with curves, 5 meters above the origin.
///
/// # Arguments
///
/// * `engine` - The engine.
/// * `curves` - The curves.
fn spawn(engine: &mut Engine, curves: Vec<Curve>) -> Entity {
    let place = Transform::at(Vec3::new(0.0, 5.0, 0.0));
    let entity = (place, PointLight::default(), Curves(curves));
    engine.world_mut().spawn(entity).unwrap()
}

/// Where an entity is.
///
/// # Arguments
///
/// * `engine` - The engine.
/// * `entity` - The entity.
fn place(engine: &Engine, entity: Entity) -> Transform {
    *engine.world().get::<Transform>(entity).unwrap()
}

/// The value of a curve at some frames.
///
/// # Arguments
///
/// * `curve` - The curve. It moves an object along X.
/// * `frames` - The frames.
fn values<const N: usize>(curve: Curve, frames: [f32; N]) -> [f32; N] {
    let mut engine = engine();
    let entity = spawn(&mut engine, vec![curve]);
    frames.map(|frame| {
        show(&mut engine, frame);
        place(&engine, entity).translation.x
    })
}

/// Checks that numbers are almost the expected ones.
///
/// # Arguments
///
/// * `values` - The numbers to check.
/// * `expected` - The numbers that they should be.
#[track_caller]
fn assert_near<const N: usize>(values: [f32; N], expected: [f32; N]) {
    let pairs = values.iter().zip(expected);
    let is_near = pairs.into_iter().all(|(a, b)| (a - b).abs() < 1e-3);
    assert!(is_near, "{values:?} instead of {expected:?}");
}

#[test]
fn a_new_curve_is_smooth_and_stays_between_its_keys() {
    let [before, first, quarter, middle, last, after] =
        values(slide(), [-5.0, 0.0, 2.5, 5.0, 10.0, 20.0]);
    assert_near(
        [before, first, middle, last, after],
        [0.0, 0.0, 5.0, 10.0, 10.0],
    );
    assert!(quarter > 0.5 && quarter < 2.0, "{quarter}");
}

/// The plugin of an interpolation may be gone: the curve is then a straight line.
#[test]
fn keys_choose_how_to_reach_the_next_one() {
    let with = |interpolation: &str, easing| {
        let mut curve = slide();
        curve.keys[0].interpolation = interpolation.to_owned();
        curve.keys[0].easing = easing;
        values(curve, [5.0, 10.0])
    };
    assert_near(with(CONSTANT, Easing::Auto), [0.0, 10.0]);
    assert_near(with(LINEAR, Easing::Auto), [5.0, 10.0]);
    assert_near(with("quadratic", Easing::Auto), [2.5, 10.0]);
    assert_near(with("quadratic", Easing::Out), [7.5, 10.0]);
    assert_near(with("unknown", Easing::Auto), [5.0, 10.0]);
}

/// A straight curve goes on in the same direction. So do smooth keys, which are flat at
/// the ends otherwise. The handle on the outside gives the direction.
#[test]
fn a_curve_can_go_on_after_its_keys() {
    let mut curve = slide();
    for key in &mut curve.keys {
        key.interpolation = LINEAR.to_owned();
    }
    curve.extrapolation = Extrapolation::Linear;
    assert_near(values(curve, [-5.0, 15.0]), [-5.0, 15.0]);

    let mut curve = slide();
    curve.extrapolation = Extrapolation::Linear;
    for key in &mut curve.keys {
        (key.left.kind, key.right.kind) = (HandleKind::Vector, HandleKind::Vector);
    }
    curve.update();
    assert_near(values(curve.clone(), [-5.0, 5.0, 15.0]), [-5.0, 5.0, 15.0]);

    let mut smooth = slide();
    smooth.extrapolation = Extrapolation::Linear;
    smooth.update();
    assert_near(values(smooth, [-5.0, 15.0]), [-5.0, 15.0]);

    curve.keys[1].right.kind = HandleKind::Free;
    curve.keys[1].move_handle(true, Vec2::new(1.0, 3.0));
    assert_near(values(curve, [5.0, 15.0]), [5.0, 25.0]);
}

/// The last modifier sees what the others did.
#[test]
fn modifiers_change_the_whole_curve() {
    let with = |settings: &[(&str, &[(&str, f32)])]| {
        let mut curve = slide();
        curve.keys[0].interpolation = LINEAR.to_owned();
        for (kind, values) in settings {
            curve.add_modifier(kind);
            let modifier = curve.modifiers.last_mut().unwrap();
            let values = values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), *value));
            modifier.settings = values.collect();
        }
        curve
    };
    let cycles = |mode| with(&[("cycles", &[("before", mode), ("after", mode)])]);
    let frames = [-2.0, 5.0, 10.0, 12.0, 20.0, 22.0];
    assert_near(
        values(cycles(1.0), frames),
        [8.0, 5.0, 10.0, 2.0, 10.0, 2.0],
    );
    assert_near(
        values(cycles(2.0), frames),
        [-2.0, 5.0, 10.0, 12.0, 20.0, 22.0],
    );
    assert_near(values(cycles(3.0), frames), [2.0, 5.0, 10.0, 8.0, 0.0, 2.0]);
    let once = with(&[("cycles", &[("after_count", 1.0)])]);
    assert_near(values(once, [12.0, 20.0, 25.0]), [2.0, 10.0, 10.0]);

    let limited = with(&[
        ("cycles", &[]),
        ("limits", &[("has_highest", 1.0), ("highest", 4.0)]),
    ]);
    assert_near(values(limited, [3.0, 8.0, 13.0]), [3.0, 4.0, 3.0]);
    assert_near(values(with(&[("stepped", &[])]), [3.0, 4.5]), [2.0, 4.0]);

    let noisy = values(with(&[("noise", &[])]), [3.0, 3.1, 7.0]);
    assert_ne!(noisy, [3.0, 3.1, 7.0]);
    assert!((noisy[0] - noisy[1]).abs() < 0.2 && (noisy[0] - 3.0).abs() <= 0.5);
    let mut off = with(&[("noise", &[])]);
    off.modifiers[0].is_on = false;
    assert_near(values(off, [3.0]), [3.0]);
}

/// Curves can also be for a field or a component that does not exist.
#[test]
fn any_number_of_any_component_is_animated() {
    let mut engine = engine();
    let light = PointLight::ID;
    let targets = [
        (target(light, "color", 1), 0.25),
        (target(light, "shadows.softness", 0), 0.75),
        (target(light, "shadows.is_on", 0), 1.0),
        (target(Transform::ID, "rotation", 1), 3.0),
        (target(light, "nothing", 0), 1.0),
        (target("test.nothing", "x", 0), 1.0),
    ];
    let curves = targets.map(|(target, value)| {
        let mut curve = Curve::new(target);
        curve.insert(1.0, value);
        curve
    });
    let entity = spawn(&mut engine, curves.into());
    show(&mut engine, 1.0);
    let light = engine.world().get::<PointLight>(entity).unwrap().clone();
    assert_eq!(light.color, Vec3::new(1.0, 0.25, 1.0));
    assert_eq!(light.shadows.softness, 0.75);
    assert!(light.shadows.is_on);
    let place = place(&engine, entity);
    assert!((place.rotation.to_axis_angle().1 - 3.0).abs() < 1e-3);
    assert_eq!(place.translation.y, 5.0);
}

/// The two other angles are kept.
#[test]
fn a_single_angle_goes_past_a_quarter_turn() {
    let mut engine = engine();
    let mut curve = Curve::new(target("scene.transform", "rotation", 0));
    curve.insert(0.0, 0.0);
    curve.insert(200.0, 200_f32.to_radians());
    curve.keys[0].interpolation = LINEAR.to_owned();
    let entity = spawn(&mut engine, vec![curve]);
    let [y, z] = [0.3, 0.2];
    let turned = |x: f32| Quat::from_euler(EulerRot::YXZ, y, x.to_radians(), z);
    let start = Transform {
        rotation: turned(0.0),
        ..Transform::default()
    };
    let start = Box::new(SetComponent::new(entity, &start));
    apply_safely(start, engine.world_mut()).unwrap();
    for x in [0.0, 45.0, 89.0, 90.0, 91.0, 100.0, 101.0, 180.0, 60.0] {
        show(&mut engine, x);
        let rotation = place(&engine, entity).rotation;
        let distance = rotation.angle_between(turned(x));
        assert!(distance < 0.01, "{x}: {distance}");
    }
}

/// A change of the curve shows at once.
#[test]
fn objects_can_be_moved_between_two_frames() {
    let mut engine = engine();
    let entity = spawn(&mut engine, vec![slide()]);
    update(&mut engine, 0.0);
    assert_eq!(place(&engine, entity).translation.x, 0.0);
    show(&mut engine, 10.0);
    let moved = Transform::at(Vec3::X * 3.0);
    *engine.world_mut().get_mut::<Transform>(entity).unwrap() = moved;
    update(&mut engine, 0.0);
    assert_eq!(place(&engine, entity), moved);
    let mut curves = Curves(vec![slide()]);
    curves.0[0].insert(10.0, 4.0);
    engine.world_mut().insert(entity, curves).unwrap();
    update(&mut engine, 0.0);
    assert_eq!(place(&engine, entity).translation.x, 4.0);
}

/// Each frame shows the time that went by before it. The last frame of the timeline
/// lasts as long as the others, then it starts again.
#[test]
fn a_game_plays_what_has_a_playback() {
    let mut engine = engine();
    let mut curve = slide();
    curve.keys[0].interpolation = LINEAR.to_owned();
    let playing = spawn(&mut engine, vec![curve.clone()]);
    let still = spawn(&mut engine, vec![curve]);
    let world = engine.world_mut();
    world.insert(playing, Playback::default()).unwrap();
    let timeline = Timeline {
        start: 0,
        end: 9,
        frames_per_second: 10.0,
    };
    world.spawn(timeline).unwrap();
    let x = |engine: &Engine, entity| place(engine, entity).translation.x;
    (0..6).for_each(|_| update(&mut engine, 0.1));
    assert_near([x(&engine, playing)], [5.0]);
    assert_eq!(x(&engine, still), 0.0);
    (0..5).for_each(|_| update(&mut engine, 0.1));
    assert_near([x(&engine, playing)], [0.0]);

    let mut playback = engine.world_mut().get_mut::<Playback>(playing).unwrap();
    playback.repeats = false;
    playback.seconds = 50.0;
    update(&mut engine, 0.1);
    assert_near([x(&engine, playing)], [9.0]);
}

#[test]
fn an_animation_keeps_its_speed_for_days() {
    let mut engine = engine();
    let playing = spawn(&mut engine, vec![slide()]);
    let playback = Playback {
        seconds: 3e5,
        ..Playback::default()
    };
    engine.world_mut().insert(playing, playback).unwrap();
    let seconds = |engine: &Engine| {
        let playback = engine.world().get::<Playback>(playing);
        playback.unwrap().seconds
    };
    update(&mut engine, 1.0 / 60.0);
    let start = seconds(&engine);
    (0..60).for_each(|_| update(&mut engine, 1.0 / 60.0));
    assert_near([seconds(&engine) - start], [1.0]);
}

#[test]
fn a_moved_key_replaces_the_one_that_it_lands_on() {
    let mut curve = slide();
    curve.insert(5.0, 1.0);
    let moved = curve.change(&BTreeSet::from([0]), |_, key| key.frame = 5.0);
    assert_eq!(moved, BTreeSet::from([0]));
    let points: Vec<_> = curve
        .keys
        .iter()
        .map(|key| (key.frame, key.value))
        .collect();
    assert_eq!(points, [(5.0, 0.0), (10.0, 10.0)]);
}

/// Goes straight along X at 10 frames per second, one meter for each frame, without repeating.
/// Returns where the object is after each tenth of a second.
///
/// # Arguments
///
/// * `speeds` - The speed of the playback before each tenth of a second.
fn places_at<const N: usize>(speeds: [f32; N]) -> [f32; N] {
    let mut engine = engine();
    let mut curve = slide();
    curve.keys[0].interpolation = LINEAR.to_owned();
    let entity = spawn(&mut engine, vec![curve]);
    let playback = Playback {
        repeats: false,
        ..Playback::default()
    };
    let world = engine.world_mut();
    world.insert(entity, playback).unwrap();
    let timeline = Timeline {
        start: 0,
        end: 9,
        frames_per_second: 10.0,
    };
    world.spawn(timeline).unwrap();
    speeds.map(|speed| {
        let playback = engine.world_mut().get_mut::<Playback>(entity);
        playback.unwrap().speed = speed;
        update(&mut engine, 0.1);
        place(&engine, entity).translation.x
    })
}

#[test]
fn a_playback_turns_around_where_it_is() {
    let turned = places_at([1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0, -1.0, 1.0, 1.0]);
    assert_near(turned, [0.0, 1.0, 2.0, 3.0, 2.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
}

/// It does not wait for the time that went by after the end.
#[test]
fn a_playback_leaves_its_end_at_once() {
    let ended = places_at([4.0, 4.0, 4.0, 4.0, 4.0, -4.0, -4.0]);
    assert_near(ended, [0.0, 4.0, 8.0, 9.0, 9.0, 9.0, 5.0]);
}

#[test]
fn a_playback_that_goes_backwards_starts_from_the_end() {
    let backwards = places_at([-4.0, -4.0, -4.0, -4.0, -4.0, 4.0, 4.0]);
    assert_near(backwards, [9.0, 5.0, 1.0, 0.0, 0.0, 0.0, 4.0]);
}

/// The other handle does not follow, so the one that is moved cannot stay in line with it.
#[test]
fn a_moved_handle_stays_where_the_user_puts_it() {
    for other in [HandleKind::Free, HandleKind::Vector] {
        let mut curve = slide();
        curve.insert(5.0, 1.0);
        curve.keys[1].right.kind = other;
        curve.update();
        let offset = Vec2::new(-2.0, 5.0);
        curve.keys[1].move_handle(false, offset);
        curve.update();
        assert_eq!(curve.keys[1].left.offset, offset, "{other:?}");
        assert_eq!(curve.keys[1].right.kind, other);
    }
}
