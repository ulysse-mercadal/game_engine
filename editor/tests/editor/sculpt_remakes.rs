//! What makes the faces of a whole sculpture again.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_areas::move_to;
use crate::sculpting::{open_ball, put_away, ready, show_ball, stroke, volume};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, names};
use editor_api::egui::{Key, Modifiers, Vec2, vec2};
use glam::Vec3;
use mesh_testing::assert_closed;
use mesh_tools_types::Selection;
use serde_json::json;

/// The middle of the ball on the screen, from the place that the other tests press.
const MIDDLE: Vec2 = vec2(-5.0, 55.0);

/// How many faces a mesh has.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn faces(mesh: &EditMesh) -> usize {
    mesh.count(Domain::Face)
}

/// How far the farthest vertex of one side is from the closest reflection of the other one.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn unlike(mesh: &EditMesh) -> f32 {
    let places = mesh.positions();
    let gaps = places.iter().map(|place| {
        let across = Vec3::new(-place.x, place.y, place.z);
        let others = places.iter().map(|other| other.distance(across));
        others.fold(f32::MAX, f32::min)
    });
    gaps.fold(0.0, f32::max)
}

#[test]
fn ctrl_r_makes_the_faces_again_with_the_mask() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    move_to(&mut window, Modifiers::NONE, MIDDLE, None);
    press(&mut window, Modifiers::COMMAND, Key::I);
    ready(&mut window);
    open_tab(&mut window, "Maillage");
    write_number(&mut window, "Taille", "0.1");
    move_to(&mut window, Modifiers::NONE, MIDDLE, None);
    press(&mut window, Modifiers::COMMAND, Key::R);
    ready(&mut window);
    let after = mesh(&window, object);
    assert_closed(&after);
    assert_ne!(faces(&after), faces(&before));
    assert!((volume(&after) - volume(&before)).abs() < 0.02 * volume(&before));
    let mask = after.values::<f32>(Domain::Vertex, names::MASK).unwrap();
    assert!(mask.iter().all(|mask| *mask > 0.99));
    assert!(Selection::of(&after).is_empty());

    write_number(&mut window, "Taille", "0.2");
    click(&mut window, "Refaire le maillage");
    ready(&mut window);
    assert!(faces(&mesh(&window, object)) < faces(&after) / 3);
    undo(&mut window);
    undo(&mut window);
    ready(&mut window);
    assert_eq!(faces(&mesh(&window, object)), faces(&before));
    no_message(&window);
}

#[test]
fn the_faces_become_quads() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    open_tab(&mut window, "Maillage");
    write_number(&mut window, "Nombre de faces", "1000");
    click(&mut window, "Faire les quadrilatères");
    ready(&mut window);
    let after = mesh(&window, object);
    assert_closed(&after);
    assert!(after.faces().all(|face| face.len() == 4));
    assert!((800..1250).contains(&faces(&after)), "{}", faces(&after));
    assert!((volume(&after) - volume(&before)).abs() < 0.02 * volume(&before));
    stroke(&mut window, Modifiers::NONE, vec2(40.0, 0.0));
    ready(&mut window);
    assert_ne!(mesh(&window, object).positions(), after.positions());
    no_message(&window);
}

#[test]
fn a_stroke_goes_on_the_new_faces() {
    let (mut window, object) = open_ball();
    open_tab(&mut window, "Maillage");
    click(&mut window, "Refaire le maillage");
    ready(&mut window);
    let before = mesh(&window, object);
    stroke(&mut window, Modifiers::NONE, vec2(40.0, 0.0));
    ready(&mut window);
    let after = mesh(&window, object);
    assert_eq!(faces(&after), faces(&before));
    assert_ne!(after.positions(), before.positions());
    no_message(&window);
}

#[test]
fn one_side_becomes_the_reflection_of_the_other() {
    let (mut window, object) = open_ball();
    click(&mut window, "Symétrie");
    click_box(&mut window, "Miroir X");
    stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
    ready(&mut window);
    assert!(unlike(&mesh(&window, object)) > 0.01);
    let hidden = put_away(&mesh(&window, object));
    assert_eq!(hidden, 0);
    open_tab(&mut window, "Maillage");
    choose_in(&mut window, "Côté à copier", "Au-dessus de 0");
    click(&mut window, "Appliquer");
    ready(&mut window);
    let after = mesh(&window, object);
    assert_closed(&after);
    assert!(unlike(&after) < 1e-3);
    no_message(&window);
}

#[test]
fn an_ai_works_on_the_whole_mesh_whatever_is_selected_or_hidden() {
    let mut session = Session::of(Copy::new(), open());
    let object = show_ball(&mut session.window);
    move_to(&mut session.window, Modifiers::NONE, MIDDLE, None);
    press(&mut session.window, Modifiers::SHIFT, Key::H);
    ready(&mut session.window);
    let settings = json!({ "kind": "mesh.symmetrize", "is_whole": true });
    run(
        &mut session,
        json!([{ "action": "mesh.operate", "settings": settings }]),
    );
    let after = mesh(&session.window, object);
    assert_eq!(put_away(&after), 0);
    assert!(unlike(&after) < 1e-3);
}
