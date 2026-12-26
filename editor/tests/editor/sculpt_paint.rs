//! Strokes that change the colors of a sculpture.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_areas::{click_tool, move_to};
use crate::sculpting::{
    CENTER, PATH, add_ball, assert_drawn, open_ball, protected, ready, stroke, take_brush,
};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, StoredMesh, names};
use editor_api::egui::{Key, Modifiers, Vec2, vec2};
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

/// Puts another mesh in place of the ball.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `mesh` - The mesh.
fn replace(window: &mut Window, mesh: EditMesh) {
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(Arc::new(mesh)));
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
    replace(&mut window, colored);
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

#[test]
fn a_filter_covers_everything_as_the_mouse_goes() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Filtre de couleur");
    stroke(&mut window, Modifiers::NONE, vec2(100.0, 0.0));
    let after = mesh(&window, object);
    assert!(after.positions() == before.positions());
    let colors = after.values::<Vec4>(Domain::Vertex, names::COLOR).unwrap();
    let is_half = |color: &Vec4| (color.w - 0.5).abs() < 0.05 && color.x > color.y;
    assert!(colors.iter().all(is_half), "{}", colors[0]);
    assert_drawn(&window, object);
    undo(&mut window);
    assert!(*mesh(&window, object) == *before);
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn escape_gives_a_color_filter_up() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Filtre de couleur");
    move_to(&mut window, Modifiers::NONE, Vec2::ZERO, Some(true));
    move_to(&mut window, Modifiers::NONE, vec2(60.0, 0.0), None);
    press(&mut window, Modifiers::NONE, Key::Escape);
    move_to(&mut window, Modifiers::NONE, vec2(90.0, 0.0), Some(false));
    ready(&mut window);
    assert!(*mesh(&window, object) == *before);
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn the_keys_swap_the_colors_and_take_one() {
    let (mut window, object) = open_ball();
    let fill = |window: &mut Window| {
        stroke(window, Modifiers::NONE, vec2(240.0, 0.0));
        ready(window);
        window.hover_at(CENTER);
        window.run_steps(1);
        strongest(&mesh(window, object))
    };
    click_tool(&mut window, "Filtre de couleur");
    let red = fill(&mut window);
    assert!(red.x > red.y * 2.0, "{red}");
    press(&mut window, Modifiers::NONE, Key::X);
    assert_eq!(fill(&mut window), Vec4::ONE);
    press(&mut window, Modifiers::NONE, Key::X);
    press(&mut window, Modifiers::SHIFT, Key::X);
    undo(&mut window);
    ready(&mut window);
    assert_eq!(fill(&mut window), Vec4::ONE);
    no_message(&window);
}

#[test]
fn an_ai_fills_a_sculpture_and_masks_a_color() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let green = json!([0.0, 1.0, 0.0]);
    let fill = json!([{
        "action": "sculpt.change",
        "settings": { "command": "sculpt.colors_fill", "color": green },
    }]);
    run(&mut session, fill);
    let colors = |session: &Session| {
        let mesh = mesh(&session.window, object);
        let colors = mesh.values::<Vec4>(Domain::Vertex, names::COLOR);
        colors.unwrap().to_vec()
    };
    assert!(
        colors(&session)
            .iter()
            .all(|color| *color == Vec4::new(0.0, 1.0, 0.0, 1.0))
    );
    let red = json!([{
        "action": "sculpt.filter",
        "settings": { "filter": "sculpt.color_fill", "color": [1.0, 0.0, 0.0], "amount": 1.0 },
    }]);
    run(&mut session, red);
    assert!(
        colors(&session)
            .iter()
            .all(|color| color.distance(Vec4::new(1.0, 0.0, 0.0, 1.0)) < 1e-5)
    );
    let mask = json!([{
        "action": "sculpt.change",
        "settings": { "command": "sculpt.mask_color", "face": 0 },
    }]);
    run(&mut session, mask);
    let count = mesh(&session.window, object).count(Domain::Vertex) as f32;
    assert_eq!(protected(&mesh(&session.window, object)), count);
}

#[test]
fn a_mask_from_a_color_goes_as_far_as_its_tolerance() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let mut ball = EditMesh::clone(&mesh(&session.window, object));
    let mut colors = vec![Vec4::W; ball.count(Domain::Vertex)];
    let first = ball.face(0).vertices().next().unwrap();
    colors[first as usize] = Vec4::ONE;
    ball.set_values(Domain::Vertex, names::COLOR, colors)
        .unwrap();
    let count = ball.count(Domain::Vertex) as f32;
    replace(&mut session.window, ball);
    let masked = [0.3, 1.0].map(|tolerance| {
        let mask = json!([{
            "action": "sculpt.change",
            "settings": { "command": "sculpt.mask_color", "face": 0, "tolerance": tolerance },
        }]);
        run(&mut session, mask);
        protected(&mesh(&session.window, object))
    });
    assert_eq!(masked, [count - 1.0, count]);
}
