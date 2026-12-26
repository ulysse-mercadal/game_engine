//! Sculptures that move as cloth.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_areas::click_tool;
use crate::sculpting::{add_ball, assert_drawn, open_ball, ready, stroke, take_brush};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::EditMesh;
use editor_api::egui::{Modifiers, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::json;

/// How many vertices are not at the same place in two versions of a mesh.
///
/// # Arguments
///
/// * `before` - A version.
/// * `after` - The other one.
fn moved(before: &EditMesh, after: &EditMesh) -> usize {
    let places = before.positions().iter().zip(after.positions());
    places.filter(|(before, after)| before != after).count()
}

#[test]
fn a_brush_takes_more_cloth_along_than_it_touches() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    let counts = ["Saisir", "Saisir le tissu"].map(|brush| {
        take_brush(&mut window, brush);
        stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
        let after = mesh(&window, object);
        assert_drawn(&window, object);
        undo(&mut window);
        ready(&mut window);
        assert_eq!(*mesh(&window, object), *before);
        moved(&before, &after)
    });
    assert!(counts[0] > 0 && counts[1] > counts[0] * 2, "{counts:?}");
    window.get_by_label("Mémoire de la forme");
    assert!(window.query_by_label("Masse").is_none());
    take_brush(&mut window, "Saisir");
    assert!(window.query_by_label("Mémoire de la forme").is_none());
    no_message(&window);
}

#[test]
fn a_cloth_filter_follows_the_mouse_both_ways() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Filtre de tissu");
    window.get_by_label("Amortissement");
    let lowest = |mesh: &EditMesh| {
        mesh.positions()
            .iter()
            .fold(0.0_f32, |low, it| low.min(it.y))
    };
    let heights = [60.0, -60.0].map(|width| {
        stroke(&mut window, Modifiers::NONE, vec2(width, 0.0));
        let low = lowest(&mesh(&window, object));
        assert_drawn(&window, object);
        undo(&mut window);
        ready(&mut window);
        low
    });
    let start = lowest(&before);
    assert!(
        heights[0] < start && heights[1] > start,
        "{heights:?} {start}"
    );
    no_message(&window);
}

#[test]
fn an_ai_sculpts_cloth() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let before = mesh(&session.window, object);
    let feel = |mass: f32| {
        json!({
            "mass": mass, "damping": 0.1, "memory": 0.0, "area": "Whole", "reach": 2.0,
            "softness": 0.5, "pins_border": false,
        })
    };
    let push = |brush: &str, mass: f32| {
        json!([{ "action": "sculpt.sculpt", "settings": {
            "brush": brush,
            "points": [[0.0, 41.0, 0.0], [0.1, 41.0, 0.0], [0.2, 41.0, 0.0]],
            "radius": 0.5,
            "cloth": feel(mass),
        } }])
    };
    run(&mut session, push("sculpt.cloth_push", 1.0));
    let after = mesh(&session.window, object);
    assert!(moved(&before, &after) > before.positions().len() / 2);
    let filter = |name: &str, mass: f32| {
        json!([{ "action": "sculpt.filter", "settings": {
            "filter": name, "amount": 0.2, "cloth": feel(mass),
        } }])
    };
    run(&mut session, filter("sculpt.cloth_gravity", 1.0));
    assert!(moved(&after, &mesh(&session.window, object)) > 0);
    let wrong = [
        (push("sculpt.draw", 1.0), "un tel tissu"),
        (push("sculpt.cloth_push", 0.0), "mass"),
        (filter("sculpt.filter_smooth", 1.0), "un tel tissu"),
        (filter("sculpt.cloth_gravity", 0.0), "mass"),
    ];
    for (actions, reason) in wrong {
        let error = session.refused("run_actions", json!({ "label": "Non", "actions": actions }));
        assert!(error.contains(reason), "{error}");
    }
}
