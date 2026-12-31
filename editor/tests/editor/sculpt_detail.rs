//! Strokes that change the size of the faces below them.

use crate::assistant::{Session, run};
use crate::painting::draw_in_a_frame;
use crate::scenes::Copy;
use crate::sculpt_goals::{assert_told, hide_others};
use crate::sculpting::{
    CENTER, assert_drawn, open_ball, ready, show_ball, stroke, take_brush, volume,
};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh};
use editor_api::egui::{Event, Key, Modifiers, PointerButton, vec2};
use mesh_testing::assert_closed;
use serde_json::{Value, json};
use std::sync::Arc;

/// How many faces a mesh has.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn faces(mesh: &EditMesh) -> usize {
    mesh.count(Domain::Face)
}

/// Lets the brushes change the faces, with long edges in the scene for the tests to be fast.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `longest` - The longest edge, in meters.
fn use_detail(window: &mut Window, longest: &str) {
    open_tab(window, "Maillage");
    click_box(window, "En sculptant");
    choose_in(window, "Mesurer", "Taille fixe");
    write_number(window, "Détail", longest);
}

#[test]
fn a_stroke_gives_more_faces_to_what_it_touches() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    use_detail(&mut window, "0.03");
    stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
    ready(&mut window);
    let after = mesh(&window, object);
    assert_closed(&after);
    assert!(faces(&after) > faces(&before) + 200, "{}", faces(&after));
    assert!(volume(&after) > volume(&before));
    assert_drawn(&window, object);
    undo(&mut window);
    ready(&mut window);
    assert_eq!(mesh(&window, object).positions(), before.positions());
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn a_brush_that_smooths_keeps_the_faces() {
    let (mut window, object) = open_ball();
    use_detail(&mut window, "0.03");
    let before = mesh(&window, object);
    stroke(&mut window, Modifiers::SHIFT, vec2(60.0, 0.0));
    ready(&mut window);
    let after = mesh(&window, object);
    assert_eq!(faces(&after), faces(&before));
    assert_ne!(after.positions(), before.positions());
    no_message(&window);
}

#[test]
fn a_stroke_that_starts_before_the_faces_are_ready_is_made_after() {
    let (mut window, object) = open_ball();
    use_detail(&mut window, "0.03");
    let start = mesh(&window, object);
    let second = CENTER + vec2(-60.0, 80.0);
    let strokes = [CENTER, second].map(|from| [from, from + vec2(40.0, 0.0)]);
    draw_in_a_frame(&mut window, &[&strokes[0], &strokes[1]]);
    ready(&mut window);
    ready(&mut window);
    let both = mesh(&window, object);
    undo(&mut window);
    ready(&mut window);
    let first = mesh(&window, object);
    assert!(faces(&start) < faces(&first) && faces(&first) < faces(&both));
    undo(&mut window);
    ready(&mut window);
    assert_eq!(faces(&mesh(&window, object)), faces(&start));
    no_message(&window);
}

#[test]
fn escape_brings_the_faces_back() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    use_detail(&mut window, "0.03");
    window.hover_at(CENTER);
    window.run_steps(1);
    window.drag_at(CENTER);
    window.run_steps(1);
    window.hover_at(CENTER + vec2(40.0, 0.0));
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.drop_at(CENTER);
    ready(&mut window);
    assert_eq!(mesh(&window, object).positions(), before.positions());
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn a_brush_only_changes_the_size_of_the_faces() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click(&mut window, "Densité");
    choose_in(&mut window, "Mesurer", "Taille fixe");
    write_number(&mut window, "Détail", "0.03");
    stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
    ready(&mut window);
    let after = mesh(&window, object);
    assert_closed(&after);
    assert!(faces(&after) > faces(&before) + 200, "{}", faces(&after));
    assert!((volume(&after) - volume(&before)).abs() < 1e-3 * volume(&before));
    no_message(&window);
}

#[test]
fn an_ai_chooses_the_size_of_the_faces() {
    let mut session = Session::of(Copy::new(), open());
    let object = show_ball(&mut session.window);
    let before = mesh(&session.window, object);
    let sculpt = |brush: &str, detail: Value| {
        let points = [[0.0, 41.0, 0.0], [0.1, 41.0, 0.0]];
        json!([{ "action": "sculpt.sculpt", "settings": {
            "brush": brush, "points": points, "radius": 0.3, "detail": detail
        } }])
    };
    let detail = json!({ "longest": [0.03] });
    run(&mut session, sculpt("sculpt.draw", detail));
    let after = mesh(&session.window, object);
    assert_closed(&after);
    assert!(faces(&after) > faces(&before) + 200, "{}", faces(&after));
    for wrong in [
        sculpt("sculpt.density", json!(null)),
        sculpt("sculpt.smooth", json!({ "longest": [0.03] })),
        sculpt("sculpt.draw", json!({ "longest": [] })),
    ] {
        let refused = json!({ "label": "Non", "actions": wrong });
        let error = session.refused("run_actions", refused);
        assert!(error.contains("cette taille"), "{error}");
    }
}

#[test]
fn a_stroke_with_nothing_to_do_says_nothing() {
    let (mut window, object) = open_ball();
    click(&mut window, "Densité");
    choose_in(&mut window, "Mesurer", "Taille fixe");
    write_number(&mut window, "Détail", "0.1");
    let before = mesh(&window, object);
    stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
    ready(&mut window);
    assert!(Arc::ptr_eq(&mesh(&window, object), &before));
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn a_late_stroke_is_forgotten_with_the_brush() {
    let (mut window, object) = open_ball();
    use_detail(&mut window, "0.03");
    let from = CENTER + vec2(-60.0, 80.0);
    let strokes = [CENTER, from].map(|from| [from, from + vec2(40.0, 0.0)]);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let events = strokes.iter().flat_map(|[from, to]| {
        [
            Event::PointerMoved(*from),
            button(*from, true),
            Event::PointerMoved(*to),
            button(*to, false),
        ]
    });
    window.input_mut().events.extend(events);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::Escape);
    ready(&mut window);
    assert!(faces(&mesh(&window, object)) > 4608);
    undo(&mut window);
    ready(&mut window);
    assert_eq!(faces(&mesh(&window, object)), 4608);
    no_message(&window);
}

#[test]
fn a_brush_that_cannot_start_says_why() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    use_detail(&mut window, "0.03");
    hide_others(&mut window, object);
    take_brush(&mut window, "Projeter sur les objets");
    stroke(&mut window, Modifiers::NONE, vec2(40.0, 0.0));
    assert_eq!(*mesh(&window, object), *before);
    assert_told(&window, "Un autre objet doit être visible");
}
