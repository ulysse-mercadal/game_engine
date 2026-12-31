//! The workspace of the animation, used with a mouse and a keyboard.

use crate::scenes::Copy;
use crate::window::*;
use animation_types::{Curves, HandleKind, Playback, Playhead, Target, Timeline};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use egui_kittest::kittest::Queryable;
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_types::Transform;
use skeleton_types::{Bone, Clip, ClipLayer, ClipPlayer, Moves, Track, Values};

const WORKSPACE: &str = "Animation";

/// The animation of a selected object.
pub fn open_animation() -> (Window, Entity) {
    let mut window = open();
    open_workspace(&mut window, WORKSPACE);
    let lamp = find(window.state().world(), "Lamp");
    click(&mut window, "Lamp");
    (window, lamp)
}

/// Where the ruler of the frames is.
///
/// # Arguments
///
/// * `window` - The window.
fn ruler(window: &Window) -> Rect {
    let rulers = window.get_all_by_role_and_label(Role::Slider, "Image actuelle");
    let found = rulers.map(|ruler| ruler.rect()).next();
    found.expect("the ruler is there")
}

/// Where a frame is from left to right, in the default view of 250 frames.
///
/// # Arguments
///
/// * `ruler` - Where the ruler is.
/// * `frame` - The frame.
fn x_of(ruler: Rect, frame: f32) -> f32 {
    let scale = ruler.width() / (249.0 * 1.12);
    ruler.center().x + (frame - 125.5) * scale
}

/// Clicks, and leaves the mouse there.
///
/// # Arguments
///
/// * `window` - The window.
/// * `place` - Where to click.
fn choose(window: &mut Window, place: Pos2) {
    click_at(window, place);
    window.hover_at(place);
    window.run_steps(1);
}

/// Clicks on the ruler to show another frame.
///
/// # Arguments
///
/// * `window` - The window.
/// * `frame` - The frame.
fn go_to(window: &mut Window, frame: f32) {
    let ruler = ruler(window);
    click_at(window, Pos2::new(x_of(ruler, frame), ruler.center().y));
}

/// The place of a key on a line of the list.
///
/// # Arguments
///
/// * `window` - The window.
/// * `line` - What the line says.
/// * `frame` - The frame.
fn key_at(window: &Window, line: &str, frame: f32) -> Pos2 {
    let row = window.get_by_role_and_label(Role::Button, line);
    Pos2::new(x_of(ruler(window), frame), row.rect().center().y)
}

/// The frames of the keys of a curve. Empty if there is no curve.
///
/// # Arguments
///
/// * `window` - The window.
/// * `entity` - The object.
/// * `property` - The property of the place of the object that it changes.
/// * `channel` - The number that it changes in this property, from 0.
pub fn frames(window: &Window, entity: Entity, property: &str, channel: u32) -> Vec<f32> {
    let target = Target {
        component: "scene.transform".to_owned(),
        property: property.to_owned(),
        channel,
    };
    let curves = window.state().world().get::<Curves>(entity);
    let curves = curves.as_deref().and_then(|curves| curves.get(&target));
    let keys = curves.map_or(&[][..], |curve| &curve.keys);
    keys.iter().map(|key| key.frame).collect()
}

/// Where an object is.
///
/// # Arguments
///
/// * `window` - The window.
/// * `entity` - The object.
fn translation(window: &Window, entity: Entity) -> Vec3 {
    let transform = window.state().world().get::<Transform>(entity);
    transform.expect("it has a place").translation
}

/// Moves with the main button held.
///
/// # Arguments
///
/// * `window` - The window.
/// * `from` - Where the mouse is pressed.
/// * `by` - How far the mouse goes.
fn drag(window: &mut Window, from: Pos2, by: Vec2) {
    window.hover_at(from);
    window.run_steps(1);
    window.drag_at(from);
    window.run_steps(1);
    for step in 1..=4 {
        window.hover_at(from + by * step as f32 / 4.0);
        window.run_steps(1);
    }
    window.drop_at(from + by);
    window.run_steps(3);
}

/// Keys at the frames 1 and 100, three units apart.
fn animated() -> (Window, Entity) {
    let (mut window, lamp) = open_animation();
    let start = translation(&window, lamp);
    go_to(&mut window, 1.0);
    press(&mut window, Modifiers::NONE, Key::I);
    go_to(&mut window, 100.0);
    write_number(&mut window, "Position X", &(start.x + 3.0).to_string());
    let above = ruler(&window).center();
    window.hover_at(above);
    press(&mut window, Modifiers::NONE, Key::I);
    (window, lamp)
}

/// It plays in the game too.
#[test]
fn keys_are_added_and_time_moves_the_object() {
    let (mut window, lamp) = animated();
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);
    assert_eq!(frames(&window, lamp, "rotation", 2), [1.0, 100.0]);
    let end = translation(&window, lamp).x;
    go_to(&mut window, 1.0);
    assert!((translation(&window, lamp).x - (end - 3.0)).abs() < 1e-3);
    go_to(&mut window, 50.0);
    let middle = translation(&window, lamp).x;
    assert!(middle > end - 2.9 && middle < end - 0.1, "{middle}");
    assert!(window.state().world().get::<Playback>(lamp).is_some());
    no_message(&window);
}

/// The other keys are still selected, and would follow without a click on this one.
#[test]
fn keys_are_dragged_and_it_can_be_undone() {
    let (mut window, lamp) = animated();
    let key = key_at(&window, "Position", 100.0);
    let moved = x_of(ruler(&window), 120.0) - key.x;
    choose(&mut window, key);
    drag(&mut window, key, vec2(moved, 0.0));
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 120.0]);
    assert_eq!(frames(&window, lamp, "rotation", 0), [1.0, 100.0]);
    undo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);
    redo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 120.0]);
    no_message(&window);
}

/// A number can be written, as in Blender.
#[test]
fn keys_follow_the_mouse_until_they_are_accepted() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 100.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::G);
    window.hover_at(place + vec2(60.0, 0.0));
    window.run_steps(2);
    let shown = frames(&window, lamp, "translation", 0);
    assert!(shown[1] > 100.0, "{shown:?}");
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);

    press(&mut window, Modifiers::NONE, Key::G);
    type_text(&mut window, "-20");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 80.0]);
    undo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);
    no_message(&window);
}

/// The copies are selected, so they can be deleted, but the object is still there.
#[test]
fn keys_are_copied_duplicated_and_deleted() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 1.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::SHIFT, Key::D);
    type_text(&mut window, "30");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(frames(&window, lamp, "translation", 1), [1.0, 31.0, 100.0]);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 1), [1.0, 100.0]);
    assert!(window.state().world().is_alive(lamp));

    choose(&mut window, place);
    window.event(editor_api::egui::Event::Copy);
    window.run_steps(2);
    go_to(&mut window, 200.0);
    window.hover_at(place);
    window.event(editor_api::egui::Event::Paste("keys".to_owned()));
    window.run_steps(3);
    assert_eq!(frames(&window, lamp, "translation", 1), [1.0, 100.0, 200.0]);
    no_message(&window);
}

#[test]
fn every_key_is_scaled_around_the_current_frame() {
    let (mut window, lamp) = animated();
    go_to(&mut window, 100.0);
    let place = key_at(&window, "Position", 60.0);
    window.hover_at(place);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::S);
    type_text(&mut window, "2");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(frames(&window, lamp, "scale", 2), [-98.0, 100.0]);
    no_message(&window);
}

#[test]
fn a_menu_changes_the_interpolation() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 1.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::T);
    click(&mut window, "Rebond");
    let curves = window.state().world().get::<Curves>(lamp);
    let curves = curves.expect("it is animated");
    assert_eq!(curves.0[0].keys[0].interpolation, "bounce");
    assert_eq!(curves.0[0].keys[1].interpolation, "bezier");
    drop(curves);
    no_message(&window);
}

#[test]
fn space_plays_and_the_length_is_saved_in_the_scene() {
    let (mut window, _) = animated();
    let frame = |window: &Window| {
        let playhead = window.state().world().resource::<Playhead>();
        playhead.unwrap().0.unwrap()
    };
    assert_eq!(frame(&window), 100.0);
    press(&mut window, Modifiers::NONE, Key::Space);
    window.run_steps(10);
    assert!(frame(&window) > 100.5, "{}", frame(&window));
    press(&mut window, Modifiers::NONE, Key::Space);
    let stopped = frame(&window);
    window.run_steps(5);
    assert_eq!(frame(&window), stopped);

    write_number(&mut window, "Fin", "60");
    let timeline = |window: &Window| {
        let timelines = window.state().world().query::<&Timeline>();
        timelines.iter().next().copied()
    };
    assert_eq!(timeline(&window).unwrap().end, 60);
    undo(&mut window);
    assert_eq!(timeline(&window), None);
    no_message(&window);
}

/// The user reads whole frames while it plays. The mouse is over the keys, or over the view.
#[test]
fn keys_that_are_added_while_it_plays_are_on_whole_frames() {
    for is_over_keys in [true, false] {
        let (mut window, lamp) = open_animation();
        go_to(&mut window, 1.0);
        let over = match is_over_keys {
            true => ruler(&window).center(),
            false => ruler(&window).center_top() - vec2(0.0, 200.0),
        };
        window.hover_at(over);
        press(&mut window, Modifiers::NONE, Key::Space);
        for _ in 0..3 {
            press(&mut window, Modifiers::NONE, Key::I);
        }
        let keys = frames(&window, lamp, "translation", 0);
        assert!(!keys.is_empty());
        assert!(keys.iter().all(|frame| frame.fract() == 0.0), "{keys:?}");
        no_message(&window);
    }
}

/// The object is recorded where it is at the frame that the user reads.
#[test]
fn keys_that_are_recorded_while_it_plays_are_on_whole_frames() {
    let (mut window, lamp) = animated();
    go_to(&mut window, 20.0);
    click(&mut window, "Enregistrer les changements en clés");
    window.hover_at(ruler(&window).center());
    press(&mut window, Modifiers::NONE, Key::Space);
    for size in ["2", "3", "4"] {
        write_number(&mut window, "Échelle X", size);
    }
    let keys = frames(&window, lamp, "scale", 0);
    assert!(keys.len() > 2, "{keys:?}");
    assert!(keys.iter().all(|frame| frame.fract() == 0.0), "{keys:?}");
}

/// The first line called "X" is for the position. Every key is in view, so they can all be
/// moved up.
#[test]
fn a_curve_is_changed_in_the_graph() {
    let (mut window, lamp) = animated();
    open_tab(&mut window, "Courbes");
    let line = window.get_all_by_role_and_label(Role::Button, "X").next();
    line.expect("the curve is listed").click();
    window.run_steps(3);
    open_tab(&mut window, "Courbe");
    click(&mut window, "Ajouter un modificateur");
    click(&mut window, "Cycles");
    let has_cycles = |window: &Window| {
        let curves = window.state().world().get::<Curves>(lamp);
        curves.unwrap().0[0].modifiers.len()
    };
    assert_eq!(has_cycles(&window), 1);
    undo(&mut window);
    assert_eq!(has_cycles(&window), 0);

    let above = ruler(&window).center_bottom() + vec2(0.0, 60.0);
    window.hover_at(above);
    press(&mut window, Modifiers::NONE, Key::A);
    press(&mut window, Modifiers::NONE, Key::G);
    press(&mut window, Modifiers::NONE, Key::Y);
    type_text(&mut window, "2");
    let value = |window: &Window| {
        let curves = window.state().world().get::<Curves>(lamp);
        curves.unwrap().0[0].keys[1].value
    };
    let before = value(&window) - 2.0;
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert!((value(&window) - before - 2.0).abs() < 1e-3);
    undo(&mut window);
    assert!((value(&window) - before).abs() < 1e-3);
    no_message(&window);
}

#[test]
fn the_handles_of_a_key_take_one_line_until_they_differ() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 100.0);
    choose(&mut window, place);
    open_tab(&mut window, "Courbes");
    let line = window.get_all_by_role_and_label(Role::Button, "X").next();
    line.expect("the curve is listed").click();
    window.run_steps(3);
    open_tab(&mut window, "Courbe");
    assert!(is_shown(&window, "Clé sélectionnée"));
    let kinds = |window: &Window| {
        let curves = window.state().world().get::<Curves>(lamp);
        let curves = curves.expect("it is animated");
        let key = &curves.0[0].keys[1];
        (key.left.kind, key.right.kind)
    };
    choose_in(&mut window, "Poignées", "Vectorielle");
    assert_eq!(kinds(&window), (HandleKind::Vector, HandleKind::Vector));
    choose_in(&mut window, "Poignées", "Une par côté…");
    choose_in(&mut window, "Poignée D", "Libre");
    assert_eq!(kinds(&window), (HandleKind::Vector, HandleKind::Free));
    choose_in(&mut window, "Poignée D", "Pareil des deux côtés");
    assert_eq!(kinds(&window), (HandleKind::Free, HandleKind::Free));
    choose_in(&mut window, "Poignées", "Une par côté…");
    choose_in(&mut window, "Poignée G", "Pareil des deux côtés");
    choose_in(&mut window, "Poignées", "Vectorielle");
    assert_eq!(kinds(&window), (HandleKind::Vector, HandleKind::Vector));
    no_message(&window);
}

#[test]
fn a_box_selects_keys_and_a_lock_protects_them() {
    let (mut window, lamp) = animated();
    let top = key_at(&window, "Position", 90.0) - vec2(0.0, 5.0);
    drag(&mut window, top, vec2(60.0, 10.0));
    window.hover_at(top);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    assert_eq!(frames(&window, lamp, "rotation", 0), [1.0, 100.0]);

    click(&mut window, "Verrouiller Rotation");
    let place = key_at(&window, "Rotation", 100.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(frames(&window, lamp, "rotation", 0), [1.0, 100.0]);
    assert!(window.state().world().is_alive(lamp));
    no_message(&window);
}

/// The middle button moves the view, and nothing else.
#[test]
fn the_view_moves_without_changing_anything() {
    let (mut window, lamp) = animated();
    let from = key_at(&window, "Position", 60.0);
    window.hover_at(from);
    window.run_steps(1);
    window.event(editor_api::egui::Event::PointerButton {
        pos: from,
        button: PointerButton::Middle,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(1);
    window.hover_at(from + vec2(40.0, 0.0));
    window.run_steps(1);
    window.event(editor_api::egui::Event::PointerButton {
        pos: from + vec2(40.0, 0.0),
        button: PointerButton::Middle,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    window.run_steps(2);
    let place = key_at(&window, "Position", 100.0) + vec2(40.0, 0.0);
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    no_message(&window);
}

/// The key to delete corrects the number, and deletes nothing.
///
/// Undoing or saving in the middle would mix what was accepted and what was not.
///
/// The click that accepts does not select something else.
#[test]
fn the_keyboard_is_for_the_keys_that_move() {
    let (mut window, lamp) = animated();
    let place = key_at(&window, "Position", 100.0);
    let both = [1.0, 100.0];
    choose(&mut window, place);
    press(&mut window, Modifiers::NONE, Key::G);
    type_text(&mut window, "20");
    press(&mut window, Modifiers::NONE, Key::Backspace);
    undo(&mut window);
    press(&mut window, Modifiers::NONE, Key::S);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 102.0]);
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(frames(&window, lamp, "translation", 0), both);

    press(&mut window, Modifiers::NONE, Key::G);
    let goal = place + vec2(60.0, 20.0);
    choose(&mut window, goal);
    let moved = frames(&window, lamp, "translation", 0);
    assert!(moved[1] > 100.0);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    undo(&mut window);
    undo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), both);
    no_message(&window);
}

#[test]
fn the_length_can_change_without_losing_the_selection() {
    let (mut window, lamp) = animated();
    write_number(&mut window, "Fin", "60");
    assert_eq!(window.state_mut().selection().entities(), [lamp]);
    undo(&mut window);
    assert_eq!(window.state_mut().selection().entities(), [lamp]);
}

#[test]
fn hidden_curves_do_not_change_in_the_graph() {
    let (mut window, lamp) = animated();
    open_tab(&mut window, "Courbes");
    click(&mut window, "Masquer Rotation");
    let above = ruler(&window).center_bottom() + vec2(0.0, 60.0);
    window.hover_at(above);
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    assert_eq!(frames(&window, lamp, "rotation", 0), [1.0, 100.0]);
    no_message(&window);
}

/// The key goes past the one at 100, so its position in the list changes.
#[test]
fn undoing_a_move_keeps_the_same_key() {
    let (mut window, lamp) = animated();
    go_to(&mut window, 200.0);
    let above = ruler(&window).center();
    window.hover_at(above);
    press(&mut window, Modifiers::NONE, Key::I);
    let first = key_at(&window, "Position", 1.0);
    choose(&mut window, first);
    let step = x_of(ruler(&window), 151.0) - x_of(ruler(&window), 1.0);
    drag(&mut window, first, vec2(step, 0.0));
    assert_eq!(
        frames(&window, lamp, "translation", 0),
        [100.0, 151.0, 200.0]
    );
    undo(&mut window);
    window.hover_at(first);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::Delete);
    assert_eq!(frames(&window, lamp, "translation", 0), [100.0, 200.0]);
}

/// Only what changed gets a key, which goes away along with the change.
///
/// Nothing is recorded in a workspace that does not show the button.
///
/// It stops with the same button.
#[test]
fn what_changes_is_recorded_as_keys() {
    let (mut window, lamp) = open_animation();
    let start = translation(&window, lamp).x;
    let record = "Enregistrer les changements en clés";
    go_to(&mut window, 1.0);
    write_number(&mut window, "Position X", "1");
    assert!(frames(&window, lamp, "translation", 0).is_empty());
    undo(&mut window);
    click(&mut window, record);
    write_number(&mut window, "Position X", "2");
    go_to(&mut window, 100.0);
    write_number(&mut window, "Position X", "5");
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0, 100.0]);
    assert!(frames(&window, lamp, "rotation", 0).is_empty());
    go_to(&mut window, 1.0);
    assert!((translation(&window, lamp).x - 2.0).abs() < 1e-3);

    undo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    undo(&mut window);
    assert!(frames(&window, lamp, "translation", 0).is_empty());
    assert_eq!(translation(&window, lamp).x, start);
    redo(&mut window);
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);

    open_workspace(&mut window, "Scène");
    write_number(&mut window, "Position X", "4");
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    undo(&mut window);
    open_workspace(&mut window, WORKSPACE);

    click(&mut window, record);
    write_number(&mut window, "Position X", "3");
    assert_eq!(frames(&window, lamp, "translation", 0), [1.0]);
    no_message(&window);
}

/// The editor shows the clip at the current frame.
///
/// The file has the real place, and the game starts and stops without what the preview
/// shows. Without a clip, the object is back.
#[test]
fn the_clips_of_a_model_are_chosen_in_a_list() {
    let copy = Copy::new();
    let mut window = copy.open();
    open_workspace(&mut window, WORKSPACE);
    let crates = find(window.state().world(), "Crates");
    click(&mut window, "Crates");
    let before = translation(&window, crates);
    let clip = |seconds: f32| {
        let up = Vec3::Y * 9.0;
        let track = Track {
            bone: "crates".to_owned(),
            translation: Values::new(vec![0.0, seconds], Moves::Linear(vec![Vec3::ZERO, up])),
            ..Track::default()
        };
        Clip {
            seconds,
            tracks: vec![track],
        }
    };
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert("robot.glb#animation/Jump", clip(2.0));
    assets.insert("robot.glb#animation/Walk", clip(1.0));
    drop(assets);
    let bone = Bone {
        name: "crates".to_owned(),
    };
    world.insert(crates, bone).unwrap();
    world.insert(crates, ClipPlayer::default()).unwrap();
    window.run_steps(2);
    window
        .get_by_role_and_label(Role::ComboBox, "Animation")
        .click();
    window.run_steps(2);
    click(&mut window, "Walk (robot.glb)");
    let player = window.state().world().get::<ClipPlayer>(crates);
    assert_eq!(player.unwrap().clip, "robot.glb#animation/Walk");
    let ruler_place = ruler(&window);
    go_to(&mut window, 13.0);
    assert_eq!(ruler_place, ruler(&window));
    assert!((translation(&window, crates).y - 4.5).abs() < 0.2);
    click(&mut window, "Ajouter à Calques");
    window.run_steps(2);
    let player = window.state().world().get::<ClipPlayer>(crates).unwrap();
    assert_eq!(player.layers, [ClipLayer::default()]);
    drop(player);
    undo(&mut window);
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert!((translation(&window, crates).y - 4.5).abs() < 0.2);
    let again = copy.open();
    let saved = find(again.state().world(), "Crates");
    assert_eq!(translation(&again, saved), before);
    click(&mut window, "Lancer");
    click(&mut window, "Arrêter");
    window.run_steps(2);
    assert!((translation(&window, crates).y - 4.5).abs() < 0.2);
    let player = window.state_mut().world_mut().get_mut::<ClipPlayer>(crates);
    player.unwrap().clip.clear();
    window.run_steps(2);
    assert_eq!(translation(&window, crates), before);
    no_message(&window);
}
