//! Strokes that change the colors of a sculpture.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpting::{
    CENTER, PATH, add_ball, assert_drawn, open_ball, ready, stroke, take_brush,
};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, StoredMesh, names};
use editor_api::egui::{Modifiers, vec2};
use engine_api::Assets;
use glam::Vec4;
use serde_json::{Value, json};
use std::sync::Arc;

/// The most covered color of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn strongest(mesh: &EditMesh) -> Vec4 {
    let colors = mesh.values::<Vec4>(Domain::Vertex, names::COLOR);
    let colors = colors.unwrap_or_default().iter().copied();
    colors.fold(Vec4::ZERO, |most, it| if it.w > most.w { it } else { most })
}

#[test]
fn a_brush_paints_and_is_undone_at_once() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    take_brush(&mut window, "Peinture douce");
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    let after = mesh(&window, object);
    assert!(after.positions() == before.positions());
    let red = strongest(&after);
    assert!(red.x > red.y * 2.0 && red.w > 0.5, "{red}");
    assert_drawn(&window, object);
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *before);
    assert_drawn(&window, object);
    redo(&mut window);
    assert_eq!(*mesh(&window, object), *after);
    window.run_steps(2);
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn control_paints_with_the_other_color() {
    let (mut window, object) = open_ball();
    take_brush(&mut window, "Peinture dure");
    stroke(&mut window, Modifiers::COMMAND, vec2(80.0, 0.0));
    let white = strongest(&mesh(&window, object));
    assert!(white.w > 0.5 && (white.x - white.y).abs() < 1e-4, "{white}");
    undo(&mut window);
    click(&mut window, "Échanger");
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    assert_eq!(strongest(&mesh(&window, object)), white);
}

#[test]
fn an_ai_paints() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let paint = |color: Value, blend: &str| {
        json!([{
            "action": "sculpt.sculpt",
            "settings": {
                "brush": "sculpt.paint_hard",
                "points": [[0.0, 41.0, 0.0], [0.1, 41.0, 0.0]],
                "radius": 0.3,
                "strength": 1.0,
                "own": [1.0, 0.0],
                "color": color,
                "blend": blend,
            },
        }])
    };
    run(&mut session, paint(json!([0.0, 0.0, 1.0]), "brushes.mix"));
    let blue = strongest(&mesh(&session.window, object));
    assert!(
        blue.distance(Vec4::new(0.0, 0.0, 1.0, 1.0)) < 0.02,
        "{blue}"
    );
    let refused = paint(json!([0.0, 0.0, 1.0]), "paint.nothing");
    let refused = json!({ "label": "Non", "actions": refused });
    let error = session.refused("run_actions", refused);
    assert!(error.contains("brushes.mix"), "{error}");
}

/// The colors of an import are by corner. What is erased completely comes back too.
#[test]
fn the_colors_of_corners_are_erased_and_come_back() {
    let (mut window, object) = open_ball();
    let mut colored = EditMesh::clone(&mesh(&window, object));
    let colors = vec![Vec4::W; colored.count(Domain::Corner)];
    colored
        .set_values(Domain::Corner, names::COLOR, colors)
        .unwrap();
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(Arc::new(colored)));
    drop(assets);
    ready(&mut window);
    let before = mesh(&window, object);
    take_brush(&mut window, "Peinture douce");
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    let after = mesh(&window, object);
    assert!(after.positions() == before.positions() && *after != *before);
    assert_drawn(&window, object);
    undo(&mut window);
    assert!(*mesh(&window, object) == *before);
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn a_stamp_covers_once_and_the_airbrush_goes_on() {
    let (mut window, object) = open_ball();
    take_brush(&mut window, "Peinture dure");
    click(&mut window, "Tracé");
    choose_in(&mut window, "Méthode", "Taille à la souris");
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    assert!(strongest(&mesh(&window, object)).w > 0.9);
    undo(&mut window);
    take_brush(&mut window, "Aérographe");
    let mut covered = [2, 80].map(|frames| {
        window.hover_at(CENTER);
        window.run_steps(1);
        window.drag_at(CENTER);
        window.run_steps(frames);
        window.drop_at(CENTER);
        window.run_steps(3);
        let cover = strongest(&mesh(&window, object)).w;
        undo(&mut window);
        cover
    });
    covered[0] += 0.1;
    assert!(covered[1] > covered[0], "{covered:?}");
}
