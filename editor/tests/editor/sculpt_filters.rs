//! The filters that change the shape of a whole sculpture.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_areas::{click_tool, move_to};
use crate::sculpting::{PATH, add_ball, open_ball, ready, show_ball, stroke, volume};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, StoredMesh, Topology, names};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use engine_api::Assets;
use glam::Quat;
use scene_types::Transform;
use serde_json::json;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

/// Holds a filter of the shape. A brush can have the same name, so this takes the one of the list in front.
///
/// # Arguments
///
/// * `window` - The window.
/// * `filter` - What the user reads.
pub fn take_filter(window: &mut Window, filter: &str) {
    click_tool(window, "Filtre");
    window
        .get_by_role_and_label(Role::ComboBox, "Effet")
        .click();
    window.run_steps(3);
    let entries = window.get_all_by_role_and_label(Role::Button, filter);
    entries.last().unwrap().click();
    window.run_steps(3);
}

#[test]
fn a_filter_is_as_strong_as_the_mouse_goes_far() {
    let (mut window, object) = open_ball();
    take_filter(&mut window, "Gonfler");
    let before = mesh(&window, object);
    let mut volumes = [40.0, 80.0, -40.0].map(|width| {
        stroke(&mut window, Modifiers::NONE, vec2(width, 0.0));
        let after = volume(&mesh(&window, object));
        undo(&mut window);
        ready(&mut window);
        assert_eq!(*mesh(&window, object), *before);
        after
    });
    let start = volume(&before);
    assert!(volumes[0] > start && volumes[2] < start);
    volumes[0] -= start;
    assert!(volumes[1] - start > volumes[0] * 1.8);
    no_message(&window);
}

#[test]
fn escape_gives_a_filter_up_and_the_brush_comes_back() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    take_filter(&mut window, "Gonfler");
    let middle = vec2(0.0, 0.0);
    move_to(&mut window, Modifiers::NONE, middle, Some(true));
    move_to(&mut window, Modifiers::NONE, vec2(60.0, 0.0), None);
    press(&mut window, Modifiers::NONE, Key::Escape);
    move_to(&mut window, Modifiers::NONE, vec2(90.0, 0.0), Some(false));
    ready(&mut window);
    assert_eq!(*mesh(&window, object), *before);
    click_tool(&mut window, "Filtre");
    stroke(&mut window, Modifiers::NONE, vec2(40.0, 0.0));
    let sculpted = mesh(&window, object);
    let positions = before.positions().iter().zip(sculpted.positions());
    let moved = positions.filter(|(a, b)| a != b).count();
    assert!(moved > 0 && moved < before.positions().len() / 2);
    no_message(&window);
}

#[test]
fn a_filter_ends_when_the_button_goes_down_again() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    take_filter(&mut window, "Gonfler");
    let place = vec2(60.0, 0.0);
    move_to(&mut window, Modifiers::NONE, vec2(0.0, 0.0), Some(true));
    move_to(&mut window, Modifiers::NONE, place, None);
    move_to(&mut window, Modifiers::NONE, place, Some(true));
    move_to(&mut window, Modifiers::NONE, place, Some(false));
    ready(&mut window);
    assert!(volume(&mesh(&window, object)) > volume(&before));
    undo(&mut window);
    ready(&mut window);
    assert_eq!(*mesh(&window, object), *before);
    no_message(&window);
}

#[test]
fn the_action_does_what_the_mouse_did() {
    let mut session = Session::of(Copy::new(), open());
    let object = show_ball(&mut session.window);
    take_filter(&mut session.window, "Gonfler");
    stroke(&mut session.window, Modifiers::NONE, vec2(100.0, 0.0));
    ready(&mut session.window);
    let drawn = mesh(&session.window, object);
    undo(&mut session.window);
    ready(&mut session.window);
    assert_ne!(*mesh(&session.window, object), *drawn);
    let settings = json!({ "filter": "sculpt.filter_inflate", "amount": 0.5 });
    let action = json!([{ "action": "sculpt.filter", "settings": settings }]);
    run(&mut session, action);
    assert_eq!(mesh(&session.window, object).positions(), drawn.positions());
}

#[test]
fn an_ai_filters_a_sculpture() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let world = session.window.state_mut().world_mut();
    let turn = Quat::from_rotation_z(FRAC_PI_2);
    world.get_mut::<Transform>(object).unwrap().rotation = turn;
    let mut assets = world.resource_mut::<Assets>().unwrap();
    let mut before = EditMesh::clone(&assets.get::<StoredMesh>(PATH).unwrap().0);
    let tops = (0..before.count(Domain::Face) as u32).map(|face| before.face_center(face).y > 0.0);
    let groups: Vec<_> = tops.map(i32::from).collect();
    let bottom = groups.iter().position(|group| *group == 0).unwrap();
    before
        .values_mut::<i32>(Domain::Face, names::GROUP)
        .copy_from_slice(&groups);
    assets.insert(PATH, StoredMesh(Arc::new(before.clone())));
    drop(assets);
    session.window.run_steps(2);
    let filter = |name: &str, settings: serde_json::Value| {
        let mut all = json!({
            "filter": name,
            "amount": 1.0,
            "axes": [true, false, false],
            "axes_of": "World",
            "pivot": [3.0, 40.0, 0.0],
            "only_group_of": bottom,
        });
        let others = settings.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(others);
        json!([{ "action": "sculpt.filter", "settings": all }])
    };
    let scale = "sculpt.filter_scale";
    for (action, reason) in [
        (filter("sculpt.nothing", json!({})), "sculpt.filter_relax"),
        (filter(scale, json!({ "only_group_of": 1_000_000 })), "face"),
        (
            filter(scale, json!({ "axes": [false, false, false] })),
            "axe",
        ),
        (
            filter("sculpt.filter_smooth", json!({ "amount": -1.0 })),
            "sens",
        ),
    ] {
        let refused = json!({ "label": "Non", "actions": action });
        let error = session.refused("run_actions", refused);
        assert!(error.contains(reason), "{error}");
    }
    run(&mut session, filter(scale, json!({})));
    let after = mesh(&session.window, object);
    let topology = Topology::new(&before);
    let mut left = 0;
    for (vertex, start) in (0..).zip(before.positions()) {
        let mut faces = topology.vertex_faces(vertex);
        let is_free = faces.any(|face| groups[face as usize] == 0);
        let start = turn * *start;
        let goal = if is_free {
            start.with_x(start.x * 2.0 - 3.0)
        } else {
            start
        };
        assert!((turn * after.position(vertex)).distance(goal) < 1e-3);
        left += usize::from(!is_free);
    }
    assert!(left > 0);
}
