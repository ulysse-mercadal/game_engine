//! Meshes that are sculpted in their workspace.

use crate::assistant::{Session, run};
use crate::painting::draw_in_a_frame;
use crate::scenes::Copy;
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::{Domain, EditMesh, EditableMesh, StoredMesh, names};
use editor_api::egui::accesskit::Role;
use editor_api::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchDeviceId,
    TouchId, TouchPhase, Vec2, pos2, vec2,
};
use egui_kittest::kittest::Queryable;
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::Vec3;
use modeling_types::MeshInSculpt;
use scene_types::{DrawnMeshes, Mesh, Transform};
use serde_json::json;
use std::sync::Arc;

const SCULPTURE: &str = "Sculpture";
pub const PATH: &str = "models/ball.mesh";
/// The middle of the view, where the ball is.
pub const CENTER: Pos2 = pos2(700.0, 450.0);

/// Adds a smooth ball of 1 meter far from the rest of the scene, and selects it.
///
/// # Arguments
///
/// * `window` - The window of the editor.
pub fn add_ball(window: &mut Window) -> Entity {
    let mut ball = mesh_testing::ball(48);
    ball.values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(Arc::new(ball)));
    drop(assets);
    let path = PATH.to_owned();
    let place = Transform::at(Vec3::new(0.0, 40.0, 0.0));
    let object = world.spawn((EditableMesh { path }, place)).unwrap();
    window.state_mut().selection().select(object);
    window.run_steps(2);
    object
}

/// A ball in the middle of the view, that can be sculpted.
pub fn open_ball() -> (Window, Entity) {
    let mut window = open();
    let object = show_ball(&mut window);
    (window, object)
}

/// Puts a ball in the middle of the view, ready to be sculpted.
///
/// # Arguments
///
/// * `window` - The window of the editor.
pub fn show_ball(window: &mut Window) -> Entity {
    let object = add_ball(window);
    ready(window);
    window.hover_at(CENTER);
    window.run_steps(1);
    press(window, Modifiers::NONE, Key::F);
    open_workspace(window, SCULPTURE);
    ready(window);
    object
}

/// Waits until the mesh can be sculpted.
///
/// # Arguments
///
/// * `window` - The window of the editor.
pub fn ready(window: &mut Window) {
    for _ in 0..4 {
        finish_tasks(window);
        window.run_steps(2);
    }
}

/// Holds the button while the mouse goes to the right.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `modifiers` - The keys that are held.
/// * `by` - How far the mouse goes.
pub fn stroke(window: &mut Window, modifiers: Modifiers, by: Vec2) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    };
    window.hover_at(CENTER);
    window.run_steps(1);
    window.input_mut().events.push(button(CENTER, true));
    window.run_steps(1);
    for step in 1..=4 {
        window.hover_at(CENTER + by * step as f32 / 4.0);
        window.run_steps(1);
    }
    window.input_mut().events.push(button(CENTER + by, false));
    window.run_steps(3);
}

/// Looks for a brush in the list, and takes it.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `brush` - What it is called.
pub fn take_brush(window: &mut Window, brush: &str) {
    write(window, "Rechercher un pinceau", brush);
    window.run_steps(2);
    click(window, brush);
}

/// Chooses what the brush does.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `way` - What the user clicks.
fn choose_way(window: &mut Window, way: &str) {
    window.get_by_role_and_label(Role::RadioButton, way).click();
    window.run_steps(2);
}

/// The volume that a mesh closes.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn volume(mesh: &EditMesh) -> f32 {
    let faces = 0..mesh.count(Domain::Face) as u32;
    let parts = faces.map(|face| mesh.face_center(face).dot(mesh.face_area_normal(face)));
    parts.sum::<f32>() / 6.0
}

/// Checks that the renderer has the mesh as it is now.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - What has the mesh.
pub fn assert_drawn(window: &Window, object: Entity) {
    let expected = mesh(window, object).parts_to_move(|_| true).remove(0);
    let world = window.state().world();
    let drawn = world.get::<DrawnMeshes>(object).unwrap();
    let assets = world.resource::<Assets>().unwrap();
    let drawn = assets.get::<Mesh>(&drawn.0[0].mesh).unwrap();
    assert_eq!(drawn.vertices().len(), expected.mesh.vertices().len());
    for (drawn, expected) in drawn.vertices().iter().zip(expected.mesh.vertices()) {
        assert_eq!(drawn.position, expected.position);
        assert_eq!(drawn.color, expected.color);
        let normals = [drawn.normal, expected.normal].map(Vec3::from);
        assert!(normals[0].distance(normals[1]) < 1e-3, "{normals:?}");
    }
}

#[test]
fn a_stroke_raises_the_surface_and_is_undone_at_once() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    assert_drawn(&window, object);
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    let after = mesh(&window, object);
    assert!(volume(&after) > volume(&before) * 1.0001);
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
fn control_digs_and_shift_smooths() {
    let (mut window, object) = open_ball();
    let before = volume(&mesh(&window, object));
    stroke(&mut window, Modifiers::COMMAND, vec2(80.0, 0.0));
    let dug = volume(&mesh(&window, object));
    assert!(dug < before * 0.9999, "{dug} is not below {before}");
    undo(&mut window);
    choose_way(&mut window, "Creuser");
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    assert_eq!(volume(&mesh(&window, object)), dug);
    choose_way(&mut window, "Ajouter");
    let bumpy = mesh(&window, object);
    stroke(&mut window, Modifiers::SHIFT, vec2(80.0, 0.0));
    let smooth = mesh(&window, object);
    let rest = |mesh: &EditMesh| {
        let distances = mesh.positions().iter().map(|it| it.length());
        distances.fold(f32::INFINITY, f32::min)
    };
    assert!(rest(&smooth) > rest(&bumpy));
}

#[test]
fn a_brush_takes_the_surface_along() {
    let (mut window, object) = open_ball();
    click(&mut window, "Saisir");
    let before = mesh(&window, object);
    stroke(&mut window, Modifiers::NONE, vec2(0.0, -60.0));
    let after = mesh(&window, object);
    let moves = before.positions().iter().zip(after.positions());
    let moves: Vec<_> = moves.map(|(from, to)| *to - *from).collect();
    let largest = moves
        .iter()
        .max_by(|a, b| a.length().total_cmp(&b.length()));
    let largest = largest.unwrap();
    assert!(largest.y > 0.05, "{largest}");
    assert!(moves.contains(&Vec3::ZERO));
    assert_drawn(&window, object);
}

/// The mouse turns around the place where the button went down.
#[test]
fn a_brush_turns_the_surface_with_the_mouse() {
    let (mut window, object) = open_ball();
    click(&mut window, "Tordre");
    let before = mesh(&window, object);
    let around = |angle: f32| CENTER + Vec2::angled(angle) * 30.0;
    draw_in_a_frame(
        &mut window,
        &[&[CENTER, around(0.0), around(-0.7), around(-1.4)]],
    );
    window.run_steps(2);
    let ends = before
        .positions()
        .iter()
        .zip(mesh(&window, object).positions().to_vec());
    let turned = ends.filter(|(from, to)| **from != *to);
    let turned: Vec<_> = turned.map(|(from, to)| (*from, to)).collect();
    assert!(turned.len() > 10);
    let volumes = [volume(&before), volume(&mesh(&window, object))];
    assert!((volumes[0] - volumes[1]).abs() < volumes[0] * 0.01);
    assert_drawn(&window, object);
}

/// A tip can be pulled out of the ball, where there is no surface below the mouse.
#[test]
fn a_brush_stretches_the_surface_out_of_the_object() {
    let (mut window, object) = open_ball();
    click(&mut window, "Serpent");
    stroke(&mut window, Modifiers::NONE, vec2(320.0, 0.0));
    let after = mesh(&window, object);
    let far = after.positions().iter().map(|it| it.length());
    assert!(far.fold(0.0, f32::max) > 1.45);
    assert_drawn(&window, object);
}

#[test]
fn a_brush_keeps_its_own_settings() {
    let (mut window, object) = open_ball();
    click(&mut window, "Couche");
    write_number(&mut window, "Hauteur", "0.3");
    click(&mut window, "Pouce");
    assert!(!is_shown(&window, "Hauteur"));
    click(&mut window, "Couche");
    write_number(&mut window, "Force", "1");
    for _ in 0..3 {
        stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
    }
    let after = mesh(&window, object);
    let far = after.positions().iter().map(|it| it.length());
    let highest = far.fold(0.0, f32::max);
    assert!((1.31..1.95).contains(&highest), "{highest}");
}

#[test]
fn escape_takes_back_a_stroke_of_a_sculpture() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    window.hover_at(CENTER);
    window.run_steps(1);
    window.drag_at(CENTER);
    window.run_steps(1);
    window.hover_at(CENTER + vec2(40.0, 0.0));
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.drop_at(CENTER);
    window.run_steps(3);
    assert!(Arc::ptr_eq(&mesh(&window, object), &before));
    assert_drawn(&window, object);
    stroke(&mut window, Modifiers::NONE, vec2(40.0, 0.0));
    assert_ne!(*mesh(&window, object), *before);
}

#[test]
fn two_strokes_of_a_sculpture_in_a_frame_are_undone_one_after_the_other() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    let first: &[Pos2] = &[CENTER, CENTER + vec2(60.0, 0.0)];
    draw_in_a_frame(&mut window, &[first]);
    let once = mesh(&window, object);
    assert_ne!(*once, *before);
    undo(&mut window);
    draw_in_a_frame(&mut window, &[first, &[CENTER]]);
    assert_drawn(&window, object);
    assert_ne!(*mesh(&window, object), *once);
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *once);
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *before);
    no_message(&window);
}

#[test]
fn the_surface_follows_a_change_from_elsewhere() {
    let (mut window, object) = open_ball();
    stroke(&mut window, Modifiers::NONE, vec2(40.0, 0.0));
    let cube = Arc::new(mesh_testing::cube());
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(cube.clone()));
    drop(assets);
    ready(&mut window);
    assert_drawn(&window, object);
    click(&mut window, "Saisir");
    write_number(&mut window, "Rayon", "400");
    stroke(&mut window, Modifiers::NONE, vec2(0.0, -40.0));
    assert_ne!(*mesh(&window, object), *cube);
    assert_drawn(&window, object);
}

/// Another object with the same mesh, next to the first one, that gets a mesh of its own.
#[test]
fn an_object_that_gets_its_own_mesh_is_sculpted_alone() {
    let mut session = Session::of(Copy::new(), open_ball().0);
    let object = session.window.state_mut().selection().main().unwrap();
    let path = PATH.to_owned();
    let world = session.window.state_mut().world_mut();
    let place = Transform::at(Vec3::new(9.0, 40.0, 0.0));
    let twin = world.spawn((EditableMesh { path }, place)).unwrap();
    ready(&mut session.window);
    let before = mesh(&session.window, twin);
    let own = json!([{ "action": "mesh.make_own", "settings": {} }]);
    run(&mut session, own);
    ready(&mut session.window);
    let window = &mut session.window;
    stroke(window, Modifiers::NONE, vec2(80.0, 0.0));
    ready(window);
    assert_ne!(*mesh(window, object), *before);
    assert_eq!(*mesh(window, twin), *before);
    assert_drawn(window, object);
    assert_drawn(window, twin);
}

#[test]
fn the_click_that_ends_a_change_of_size_keeps_the_selection() {
    let (mut window, object) = open_ball();
    window.hover_at(CENTER);
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::F);
    window.hover_at(CENTER + vec2(380.0, 0.0));
    window.run_steps(1);
    window.drag_at(CENTER + vec2(380.0, 0.0));
    window.run_steps(1);
    window.drop_at(CENTER + vec2(380.0, 0.0));
    window.run_steps(2);
    assert_eq!(window.state_mut().selection().main(), Some(object));
}

#[test]
fn a_click_that_takes_nothing_along_changes_nothing() {
    let (mut window, object) = open_ball();
    click(&mut window, "Saisir");
    let before = mesh(&window, object);
    for step in 0..4 {
        let place = CENTER + vec2(13.0, 7.0) * step as f32;
        draw_in_a_frame(&mut window, &[&[place]]);
        window.run_steps(2);
    }
    assert!(Arc::ptr_eq(&mesh(&window, object), &before));
}

#[test]
fn a_stroke_can_start_beside_the_surface() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    let beside = CENTER - vec2(300.0, 0.0);
    draw_in_a_frame(&mut window, &[&[beside, CENTER, beside]]);
    window.run_steps(2);
    assert!(volume(&mesh(&window, object)) > volume(&before));
    assert_drawn(&window, object);
}

#[test]
fn nothing_is_sculpted_out_of_the_workspace() {
    let (mut window, object) = open_ball();
    let sculpted = |window: &Window| {
        let world = window.state().world();
        world.resource::<MeshInSculpt>().unwrap().object
    };
    assert_eq!(sculpted(&window), Some(object));
    open_workspace(&mut window, "Scène");
    ready(&mut window);
    assert_eq!(sculpted(&window), None);
}

/// How much of a mesh is protected, over all its vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn protected(mesh: &EditMesh) -> f32 {
    let mask = mesh.values::<f32>(Domain::Vertex, names::MASK);
    mask.map_or(0.0, |mask| mask.iter().sum())
}

/// Clicks on the brush that protects, or on the menu of the view, which is on its right.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `is_brush` - Whether it is the brush.
fn click_mask(window: &mut Window, is_brush: bool) {
    let both = window.get_all_by_role_and_label(Role::Button, "Masque");
    let mut both: Vec<_> = both.collect();
    both.sort_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    both[usize::from(!is_brush)].click();
    window.run_steps(3);
}

/// Chooses a change of the mask in the menu over the view.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `change` - What the user reads. If the menu does not show it, it is in the one of what takes a part of the mesh.
fn change_mask(window: &mut Window, change: &str) {
    click_mask(window, false);
    if !is_shown(window, change) {
        click(window, "En prendre une partie");
    }
    click(window, change);
    ready(window);
}

#[test]
fn what_the_mask_protects_is_not_sculpted() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_mask(&mut window, true);
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    let masked = mesh(&window, object);
    assert_eq!(masked.positions(), before.positions());
    assert!(protected(&masked) > 1.0);
    stroke(&mut window, Modifiers::SHIFT, vec2(80.0, 0.0));
    let soft = mesh(&window, object);
    assert_eq!(soft.positions(), before.positions());
    assert_ne!(protected(&soft), protected(&masked));
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *masked);
    press(&mut window, Modifiers::COMMAND, Key::I);
    ready(&mut window);
    let inverted = protected(&mesh(&window, object));
    let count = before.count(Domain::Vertex) as f32;
    assert!((inverted + protected(&masked) - count).abs() < 0.1);
    press(&mut window, Modifiers::ALT, Key::M);
    ready(&mut window);
    assert_eq!(protected(&mesh(&window, object)), 0.0);
    no_message(&window);
}

#[test]
fn the_whole_mask_changes_at_once() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    change_mask(&mut window, "Tout protéger");
    let all = mesh(&window, object);
    assert_eq!(protected(&all), before.count(Domain::Vertex) as f32);
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    assert_eq!(*mesh(&window, object), *all);
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *before);
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    assert_ne!(mesh(&window, object).positions(), before.positions());
    no_message(&window);
}

/// The shortcut comes while the button is down, and Ctrl is already held to do the opposite.
#[test]
fn a_shortcut_of_the_mask_does_not_stop_a_stroke() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    let button = |pressed| Event::PointerButton {
        pos: CENTER,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::COMMAND,
    };
    window.input_mut().events.push(button(true));
    window.run_steps(2);
    press(&mut window, Modifiers::COMMAND, Key::I);
    window.input_mut().events.push(button(false));
    ready(&mut window);
    let after = mesh(&window, object);
    assert_ne!(after.positions(), before.positions());
    assert_eq!(protected(&after), 0.0);
}

/// What was computed for the mesh is not drawn once it is not sculpted anymore.
#[test]
fn the_mask_is_only_shown_on_the_mesh_that_is_sculpted() {
    let _alone = crate::use_gpu_alone();
    for gpu in render_testing::all() {
        let mut window = crate::open_project_with_gpu(&project(), gpu);
        let object = show_ball(&mut window);
        let middle = |window: &mut Window| {
            ready(window);
            let image = crate::picture(window, gpu);
            image.get_pixel(CENTER.x as u32, CENTER.y as u32 + 60).0[0]
        };
        let free = middle(&mut window);
        change_mask(&mut window, "Tout protéger");
        let masked = middle(&mut window);
        assert!(masked < free / 4 * 3, "{masked}, {free}");
        window.state_mut().selection().clear();
        assert_eq!(middle(&mut window), free);
        window.state_mut().selection().select(object);
        assert_eq!(middle(&mut window), masked);
    }
}

#[test]
fn what_is_hidden_keeps_its_mask() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let mut hidden = EditMesh::clone(&mesh(&session.window, object));
    hidden.values_mut::<bool>(Domain::Vertex, names::HIDDEN)[..9].fill(true);
    let count = hidden.count(Domain::Vertex) as f32;
    let world = session.window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(Arc::new(hidden)));
    drop(assets);
    let change = json!([{ "action": "sculpt.change", "settings": {} }]);
    run(&mut session, change);
    assert_eq!(protected(&mesh(&session.window, object)), count - 9.0);
}

#[test]
fn a_mask_at_random_is_another_one_each_time() {
    let (mut window, object) = open_ball();
    window.get_by_role_and_label(Role::Tab, "Masque").click();
    window.run_steps(3);
    let mut masks = [0.0; 2];
    for value in &mut masks {
        click(&mut window, "Au hasard, par sommet");
        ready(&mut window);
        *value = protected(&mesh(&window, object));
    }
    assert!(masks[0] > 0.0);
    assert_ne!(masks[0], masks[1]);
    no_message(&window);
}

#[test]
fn an_ai_changes_a_mask() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let change = |command: &str| {
        json!([{
            "action": "sculpt.change",
            "settings": { "command": command, "times": 3 },
        }])
    };
    run(&mut session, change("sculpt.mask_random"));
    let random = protected(&mesh(&session.window, object));
    run(&mut session, change("sculpt.mask_grow"));
    assert!(protected(&mesh(&session.window, object)) > random);
    let refused = json!({ "label": "Non", "actions": change("sculpt.nothing") });
    let error = session.refused("run_actions", refused);
    assert!(error.contains("sculpt.mask_shrink"), "{error}");
}

/// The group of each face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn groups(mesh: &EditMesh) -> Vec<i32> {
    let groups = mesh.values::<i32>(Domain::Face, names::GROUP);
    groups.map_or_else(|| vec![0; mesh.count(Domain::Face)], <[i32]>::to_vec)
}

/// How many faces are put away.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn put_away(mesh: &EditMesh) -> usize {
    let hidden = mesh.values::<bool>(Domain::Face, names::HIDDEN);
    hidden.map_or(0, |hidden| hidden.iter().filter(|it| **it).count())
}

/// Presses a shortcut while the mouse is over the ball, and waits for what it does.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `modifiers` - The keys that are held.
/// * `key` - The key.
fn press_over_ball(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.hover_at(CENTER);
    window.run_steps(1);
    press(window, modifiers, key);
    ready(window);
}

#[test]
fn a_brush_puts_faces_in_groups() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click(&mut window, "Groupe");
    stroke(&mut window, Modifiers::NONE, Vec2::ZERO);
    let one = mesh(&window, object);
    let size = |mesh: &EditMesh, group| groups(mesh).iter().filter(|it| **it == group).count();
    assert_eq!(one.positions(), before.positions());
    assert!(size(&one, 1) > 3);
    stroke(&mut window, Modifiers::COMMAND, vec2(80.0, 0.0));
    assert!(size(&mesh(&window, object), 1) > size(&one, 1));
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *one);
    press_over_ball(&mut window, Modifiers::COMMAND, Key::W);
    let grown = mesh(&window, object);
    assert!(size(&grown, 1) > size(&one, 1));
    press_over_ball(&mut window, Modifiers::COMMAND | Modifiers::ALT, Key::W);
    assert!(size(&mesh(&window, object), 1) < size(&grown, 1));
    stroke(&mut window, Modifiers::SHIFT, vec2(80.0, 0.0));
    assert_ne!(mesh(&window, object).positions(), before.positions());
    no_message(&window);
}

#[test]
fn a_group_is_put_away_and_the_rest_is_sculpted() {
    let (mut window, object) = open_ball();
    click(&mut window, "Groupe");
    stroke(&mut window, Modifiers::NONE, Vec2::ZERO);
    let one = mesh(&window, object);
    let own = groups(&one).iter().filter(|group| **group == 1).count();
    let all = one.count(Domain::Face);
    press_over_ball(&mut window, Modifiers::SHIFT, Key::H);
    assert_eq!(put_away(&mesh(&window, object)), all - own);
    press_over_ball(&mut window, Modifiers::SHIFT, Key::H);
    assert_eq!(put_away(&mesh(&window, object)), 0);
    press_over_ball(&mut window, Modifiers::NONE, Key::H);
    let hole = mesh(&window, object);
    assert_eq!(put_away(&hole), own);
    press_over_ball(&mut window, Modifiers::NONE, Key::PageUp);
    assert!(put_away(&mesh(&window, object)) < own);
    press_over_ball(&mut window, Modifiers::NONE, Key::PageDown);
    press_over_ball(&mut window, Modifiers::ALT, Key::H);
    let whole = mesh(&window, object);
    assert_eq!((put_away(&whole), groups(&whole)), (0, groups(&one)));
    no_message(&window);
}

/// The ball is seen through the hole, from the inside.
#[test]
fn what_is_put_away_is_not_sculpted() {
    let (mut window, object) = open_ball();
    click(&mut window, "Groupe");
    stroke(&mut window, Modifiers::NONE, Vec2::ZERO);
    press_over_ball(&mut window, Modifiers::NONE, Key::H);
    let before = mesh(&window, object);
    let hidden = before.values::<bool>(Domain::Vertex, names::HIDDEN);
    let hidden = hidden.unwrap().to_vec();
    click(&mut window, "Dessiner");
    stroke(&mut window, Modifiers::NONE, vec2(120.0, 0.0));
    let after = mesh(&window, object);
    assert_ne!(before.positions(), after.positions());
    let ends = before.positions().iter().zip(after.positions());
    assert!(
        ends.zip(&hidden)
            .all(|((a, b), is_hidden)| !is_hidden || a == b)
    );
    assert!(hidden.contains(&true));
}

/// The colors are on what is sculpted, and nowhere else.
#[test]
fn the_groups_have_colors_while_they_are_sculpted() {
    let _alone = crate::use_gpu_alone();
    for gpu in render_testing::all() {
        let mut window = crate::open_project_with_gpu(&project(), gpu);
        let object = show_ball(&mut window);
        let middle = |window: &mut Window| {
            ready(window);
            let image = crate::picture(window, gpu);
            image.get_pixel(CENTER.x as u32, CENTER.y as u32 + 60).0
        };
        let gray = middle(&mut window);
        click(&mut window, "Groupes de faces");
        click(&mut window, "Créer depuis");
        click(&mut window, "Par normales");
        let colored = middle(&mut window);
        assert_ne!(colored, gray);
        window.state_mut().selection().clear();
        assert_eq!(middle(&mut window), gray);
        window.state_mut().selection().select(object);
        assert_eq!(middle(&mut window), colored);
    }
}

#[test]
fn the_brushes_keep_what_the_user_protects() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let (_, all) = change(&before, &mesh(&window, object));
    undo(&mut window);
    click(&mut window, "Atténuation");
    click(&mut window, "Protection automatique");
    click_box(&mut window, "Même côté");
    write_number(&mut window, "Limite", "2");
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let (_, few) = change(&before, &mesh(&window, object));
    assert!(few > 0 && few < all / 2, "{few}, {all}");
    undo(&mut window);
    click_box(&mut window, "Même côté");
    assert!(!is_shown(&window, "Limite"));
    choose_in(&mut window, "Relief gardé", "Bosses");
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let bumps = mesh(&window, object);
    let highest = |mesh: &EditMesh| change(&before, mesh).0;
    assert!(change(&before, &bumps).1 > few);
    undo(&mut window);
    choose_in(&mut window, "Relief gardé", "Non");
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    assert!(highest(&mesh(&window, object)) > highest(&bumps));
    no_message(&window);
}

#[test]
fn an_ai_sculpts_with_a_guard() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let before = mesh(&session.window, object);
    let stroke = |guard: &str, value: f32| {
        json!([{
            "action": "sculpt.sculpt",
            "settings": {
                "points": [[0.0, 41.0, 0.0]],
                "radius": 0.5,
                "guards": [{ "guard": guard, "value": value }],
            },
        }])
    };
    run(&mut session, stroke("sculpt.mesh_borders", 2.0));
    let after = mesh(&session.window, object);
    assert_ne!(before.positions(), after.positions());
    let wrong = [
        (stroke("sculpt.nothing", 0.0), "sculpt.same_group"),
        (stroke("sculpt.same_side", 200.0), "180"),
    ];
    for (actions, reason) in wrong {
        let refused = json!({ "label": "Non", "actions": actions });
        let error = session.refused("run_actions", refused);
        assert!(error.contains(reason), "{error}");
    }
}

#[test]
fn an_ai_makes_groups_and_puts_one_away() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let change = |command: &str, face: u32| {
        json!([{
            "action": "sculpt.change",
            "settings": { "command": command, "face": face },
        }])
    };
    let mut selected = EditMesh::clone(&mesh(&session.window, object));
    selected.values_mut::<bool>(Domain::Face, names::SELECTED)[..9].fill(true);
    let world = session.window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(Arc::new(selected)));
    drop(assets);
    run(&mut session, change("sculpt.group_selected", 0));
    run(&mut session, change("sculpt.hide_group", 0));
    assert_eq!(put_away(&mesh(&session.window, object)), 9);
    let actions = json!({ "label": "Non", "actions": change("sculpt.group_seams", 0) });
    session.refused("run_actions", actions);
}

#[test]
fn an_ai_sculpts() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let before = mesh(&session.window, object);
    let stroke = |brush: &str| {
        let points = [[0.0, 41.0, 0.0], [0.1, 41.0, 0.0], [0.2, 41.0, 0.0]];
        json!([{
            "action": "sculpt.sculpt",
            "settings": { "brush": brush, "points": points, "radius": 0.3 },
        }])
    };
    run(&mut session, stroke("sculpt.draw"));
    let raised = mesh(&session.window, object);
    assert!(volume(&raised) > volume(&before));
    let plane = json!({ "facing": "View", "offset": -0.2 });
    let flat = json!([{
        "action": "sculpt.sculpt",
        "settings": {
            "brush": "sculpt.flatten",
            "points": [[0.0, 41.1, 0.0]],
            "radius": 0.3,
            "eye": [0.0, 50.0, 0.0],
            "hardness": 1.0,
            "spacing": 0.5,
            "strength": 1.0,
            "plane": plane,
        },
    }]);
    run(&mut session, flat);
    assert!(volume(&mesh(&session.window, object)) < volume(&raised));
    let refused = json!({ "label": "Non", "actions": stroke("sculpt.nothing") });
    let error = session.refused("run_actions", refused);
    assert!(error.contains("sculpt.grab"), "{error}");
    let below = json!([{ "action": "sculpt.sculpt", "settings": { "radii": [-1.0] } }]);
    session.refused("run_actions", json!({ "label": "Non", "actions": below }));
    let own = json!([{
        "action": "sculpt.sculpt",
        "settings": { "brush": "sculpt.crease", "own": [100.0] },
    }]);
    let error = session.refused("run_actions", json!({ "label": "Non", "actions": own }));
    assert!(error.contains("Resserrement"), "{error}");
}

#[test]
fn the_panel_says_why_nothing_can_be_sculpted() {
    let mut window = open();
    window.state_mut().selection().clear();
    open_workspace(&mut window, SCULPTURE);
    let help = "Sélectionnez un objet qui a un maillage";
    assert!(window.query_all_by_label(help).next().is_some());
    window.get_by_label("Rechercher un pinceau").click();
    window.run_steps(1);
    type_text(&mut window, "liss");
    window.run_steps(2);
    assert!(is_shown(&window, "Lisser") && !is_shown(&window, "Saisir"));
}

/// How far a mesh goes from its middle, then how many vertices are not where they were.
///
/// # Arguments
///
/// * `before` - The mesh before.
/// * `after` - The mesh now.
fn change(before: &EditMesh, after: &EditMesh) -> (f32, usize) {
    let highest = after.positions().iter().map(|it| it.length());
    let ends = before.positions().iter().zip(after.positions());
    let moved = ends.filter(|(from, to)| from != to).count();
    (highest.fold(0.0, f32::max), moved)
}

#[test]
fn a_single_dot_follows_the_mouse_and_ends_where_the_button_goes_up() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click(&mut window, "Tracé");
    choose_in(&mut window, "Méthode", "Point à placer");
    stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
    let slow = mesh(&window, object);
    assert_drawn(&window, object);
    undo(&mut window);
    let places = [CENTER, CENTER + vec2(60.0, 0.0)];
    draw_in_a_frame(&mut window, &[&places]);
    assert_eq!(*mesh(&window, object), *slow);
    undo(&mut window);
    draw_in_a_frame(&mut window, &[&places[1..]]);
    assert_eq!(*mesh(&window, object), *slow);
    assert_ne!(*slow, *before);
    undo(&mut window);
    assert_eq!(*mesh(&window, object), *before);
}

#[test]
fn the_mouse_gives_its_size_to_a_brush_that_stays_in_place() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click(&mut window, "Tracé");
    choose_in(&mut window, "Méthode", "Taille à la souris");
    stroke(&mut window, Modifiers::NONE, vec2(90.0, 0.0));
    let (_, large) = change(&before, &mesh(&window, object));
    assert_drawn(&window, object);
    undo(&mut window);
    stroke(&mut window, Modifiers::NONE, vec2(30.0, 0.0));
    let (_, small) = change(&before, &mesh(&window, object));
    assert!(small > 0 && large > small * 4, "{large}, {small}");
    undo(&mut window);
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    assert!(Arc::ptr_eq(&mesh(&window, object), &before) || *mesh(&window, object) == *before);
    no_message(&window);
}

#[test]
fn a_line_is_drawn_when_the_button_goes_up() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    let end = CENTER + vec2(80.0, 0.0);
    draw_in_a_frame(&mut window, &[&[CENTER, end]]);
    let straight = mesh(&window, object);
    undo(&mut window);
    click(&mut window, "Tracé");
    choose_in(&mut window, "Méthode", "Ligne droite");
    draw_in_a_frame(&mut window, &[&[CENTER, CENTER + vec2(0.0, 90.0), end]]);
    assert_eq!(*mesh(&window, object), *straight);
    assert_ne!(*straight, *before);
}

#[test]
fn an_airbrush_goes_on_while_the_button_is_down() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    write(&mut window, "Rechercher un pinceau", "Dessiner");
    click(&mut window, "Tracé");
    choose_in(&mut window, "Méthode", "Aérographe");
    let mut held = |frames: usize| {
        window.hover_at(CENTER);
        window.run_steps(1);
        window.drag_at(CENTER);
        window.run_steps(frames);
        window.drop_at(CENTER);
        window.run_steps(3);
        let (highest, _) = change(&before, &mesh(&window, object));
        undo(&mut window);
        highest
    };
    let heights = [held(2), held(80)];
    assert!(heights[1] > heights[0] + 0.01, "{heights:?}");
}

#[test]
fn a_brush_measured_in_the_scene_looks_smaller_from_afar() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    measure_in_scene(&mut window, "0.3");
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let width_of_a_side = |after: &EditMesh| {
        let ends = before.positions().iter().zip(after.positions());
        let moved = ends.filter(|(from, to)| from != to && from.x > 0.0);
        let moved: Vec<_> = moved.map(|(from, _)| *from).collect();
        let distances = moved.iter().map(|it| it.distance(moved[0]));
        distances.fold(0.0, f32::max)
    };
    let near = width_of_a_side(&mesh(&window, object));
    undo(&mut window);
    window.hover_at(CENTER);
    window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, -3.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: MouseWheelSource::Unknown,
    });
    window.run_steps(30);
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let far = width_of_a_side(&mesh(&window, object));
    assert!((0.5..0.6).contains(&near), "{near}");
    assert!((0.5..0.6).contains(&far), "{far}");
}

/// Measures the brush in the scene.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `radius` - Its size, in meters.
fn measure_in_scene(window: &mut Window, radius: &str) {
    click(window, "Mesurer le rayon");
    let scene = window.get_by_role_and_label(Role::RadioButton, "Scène");
    scene.click();
    window.run_steps(2);
    write_number(window, "Rayon", radius);
}

/// How many vertices a click touches.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - What has the mesh.
fn touched_by_a_click(window: &mut Window, object: Entity) -> usize {
    let before = mesh(window, object);
    draw_in_a_frame(window, &[&[CENTER]]);
    let (_, moved) = change(&before, &mesh(window, object));
    undo(window);
    moved
}

/// The size that F gives is the one that the mouse shows, whatever it is measured with.
#[test]
fn f_changes_a_size_measured_in_the_scene() {
    let (mut window, object) = open_ball();
    let grow = |window: &mut Window| {
        window.hover_at(CENTER);
        window.run_steps(1);
        press(window, Modifiers::NONE, Key::F);
        window.hover_at(CENTER + vec2(60.0, 0.0));
        window.run_steps(2);
        press(window, Modifiers::NONE, Key::Enter);
    };
    write_number(&mut window, "Rayon", "10");
    grow(&mut window);
    let on_screen = touched_by_a_click(&mut window, object);
    measure_in_scene(&mut window, "0.001");
    assert!(touched_by_a_click(&mut window, object) < 3);
    grow(&mut window);
    let in_scene = touched_by_a_click(&mut window, object);
    assert!(
        in_scene > 20 && in_scene < on_screen,
        "{in_scene}, {on_screen}"
    );
}

/// There is no limit in points for a size that is measured in the scene.
#[test]
fn keys_change_a_size_measured_in_the_scene() {
    let (mut window, object) = open_ball();
    measure_in_scene(&mut window, "5");
    let whole = touched_by_a_click(&mut window, object);
    window.hover_at(CENTER);
    window.run_steps(1);
    for _ in 0..18 {
        press(&mut window, Modifiers::NONE, Key::OpenBracket);
    }
    let part = touched_by_a_click(&mut window, object);
    assert!(part > 0 && part < whole / 4, "{part}, {whole}");
}

/// The circle that the mouse shows is the one of the current brush.
#[test]
fn shift_smooths_with_the_size_of_the_current_brush() {
    let (mut window, object) = open_ball();
    click(&mut window, "Mesurer le rayon");
    click_box(&mut window, "Partagé");
    write_number(&mut window, "Rayon", "150");
    let before = mesh(&window, object);
    stroke(&mut window, Modifiers::SHIFT, Vec2::ZERO);
    let (_, wide) = change(&before, &mesh(&window, object));
    undo(&mut window);
    click(&mut window, "Lisser");
    stroke(&mut window, Modifiers::NONE, Vec2::ZERO);
    let (_, narrow) = change(&before, &mesh(&window, object));
    assert!(wide > narrow * 4, "{wide}, {narrow}");
}

#[test]
fn a_pen_that_is_pushed_softly_sculpts_less() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    let mut touched = |force: Option<f32>| {
        let touch = |phase| Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(1),
            phase,
            pos: CENTER,
            force,
        };
        window.hover_at(CENTER);
        window.run_steps(1);
        let press = Event::PointerButton {
            pos: CENTER,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let events = &mut window.input_mut().events;
        events.extend([touch(TouchPhase::Start), press]);
        window.run_steps(1);
        let lifted = Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(1),
            phase: TouchPhase::Move,
            pos: CENTER,
            force: force.map(|_| 0.01),
        };
        window.input_mut().events.push(lifted);
        window.drop_at(CENTER);
        window.run_steps(3);
        let (highest, _) = change(&before, &mesh(&window, object));
        undo(&mut window);
        highest - change(&before, &before).0
    };
    let [soft, hard, mouse] = [Some(0.3), Some(1.0), None].map(&mut touched);
    assert!(soft > 0.0 && hard > soft * 2.0, "{soft}, {hard}");
    assert_eq!(hard, mouse);
}

#[test]
fn a_brush_does_the_same_around_an_axis_but_not_along_a_locked_one() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click(&mut window, "Symétrie");
    click_box(&mut window, "Verrouiller Y");
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let (_, two) = change(&before, &mesh(&window, object));
    let after = mesh(&window, object);
    let mut heights = before.positions().iter().zip(after.positions());
    assert!(heights.all(|(from, to)| from.y == to.y));
    undo(&mut window);
    click_box(&mut window, "Répéter Z");
    let has = |field: &str| {
        let field = window.query_by_role_and_label(Role::SpinButton, field);
        field.is_some()
    };
    assert!(has("Distance Z") && !has("Distance X"));
    click_box(&mut window, "Répéter Z");
    click(&mut window, "Autour d’un axe");
    write_number(&mut window, "Copies Y", "5");
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let (_, ten) = change(&before, &mesh(&window, object));
    assert!(ten > two * 2, "{ten}, {two}");
}

/// A project with an image that is light on the right of its middle, and one that is broken.
fn with_images() -> Copy {
    let copy = Copy::new();
    let folder = copy.0.path().join("models");
    let pixels = image::GrayImage::from_fn(8, 8, |x, _| {
        image::Luma([if (4..7).contains(&x) { 255 } else { 0 }])
    });
    pixels.save(folder.join("half.png")).unwrap();
    std::fs::write(folder.join("broken.png"), "not an image").unwrap();
    copy
}

#[test]
fn the_image_of_a_brush_makes_it_weaker_where_it_is_dark() {
    let copy = with_images();
    let mut window = copy.open();
    let object = show_ball(&mut window);
    let before = mesh(&window, object);
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let (_, all) = change(&before, &mesh(&window, object));
    undo(&mut window);
    click(&mut window, "Texture du pinceau");
    assert!(window.query_by_label("Placer").is_none());
    choose_image(&mut window, "half.png");
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    let after = mesh(&window, object);
    let (_, half) = change(&before, &after);
    assert!(half > 0 && half < all * 3 / 4, "{half}, {all}");
    undo(&mut window);
    assert_eq!(mesh(&window, object).positions(), before.positions());
    choose_image(&mut window, "broken.png");
    window.get_by_label("L'image ne peut pas être lue.");
    draw_in_a_frame(&mut window, &[&[CENTER]]);
    assert_eq!(change(&before, &mesh(&window, object)).1, all);
}

/// Chooses the image of the brush.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `image` - The name of its file.
fn choose_image(window: &mut Window, image: &str) {
    let field = window.get_by_role_and_label(Role::ComboBox, "Image");
    field.click();
    window.run_steps(2);
    click(window, image);
    ready(window);
}

#[test]
fn an_ai_sculpts_with_an_image() {
    let copy = with_images();
    let window = copy.open();
    let mut session = Session::of(copy, window);
    let object = add_ball(&mut session.window);
    let before = mesh(&session.window, object);
    let stroke = |image: &str| {
        json!([{
            "action": "sculpt.sculpt",
            "settings": {
                "points": [[0.0, 41.0, 0.0]],
                "radius": 0.5,
                "eye": [0.0, 50.0, 0.0],
                "texture": { "image": image },
            },
        }])
    };
    run(&mut session, stroke("models/half.png"));
    let after = mesh(&session.window, object);
    let moved = before.positions().iter().zip(after.positions());
    let moved: Vec<_> = moved.filter(|(from, to)| from != to).collect();
    assert!(!moved.is_empty() && moved.iter().all(|(from, _)| from.x > -0.1));
    for (image, reason) in [
        ("nothing", "introuvable"),
        ("broken", "ne peut pas être lue"),
    ] {
        let image = format!("models/{image}.png");
        let actions = json!({ "label": "Non", "actions": stroke(&image) });
        let error = session.refused("run_actions", actions);
        assert!(error.contains(reason), "{error}");
    }
}

/// The other objects that have a mesh that can be edited.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - The one to leave out.
fn others(window: &Window, object: Entity) -> Vec<Entity> {
    let all = window.state().world().query::<(Entity, &EditableMesh)>();
    let all = all.iter().map(|(entity, _)| entity);
    all.filter(|entity| *entity != object).collect()
}

#[test]
fn what_is_protected_goes_in_another_object() {
    let (mut window, object) = open_ball();
    let count = others(&window, object).len();
    click_mask(&mut window, true);
    stroke(&mut window, Modifiers::NONE, vec2(80.0, 0.0));
    let before = mesh(&window, object);
    for (command, takes) in [("Extraire en objet", false), ("Trancher en objet", true)] {
        change_mask(&mut window, command);
        let found = others(&window, object);
        assert_eq!(found.len(), count + 1, "{command}");
        let faces = |mesh: &EditMesh| mesh.count(Domain::Face);
        let left = faces(&mesh(&window, object));
        assert_eq!(left < faces(&before), takes, "{command}");
        let pieces = found.iter().map(|it| faces(&mesh(&window, *it)));
        assert!(pieces.min().unwrap() > 0, "{command}");
        undo(&mut window);
        ready(&mut window);
        assert_eq!(others(&window, object).len(), count);
        assert_eq!(*mesh(&window, object), *before);
    }
    let path = PATH.to_owned();
    let world = window.state_mut().world_mut();
    let twin = world.spawn((EditableMesh { path }, Transform::default()));
    change_mask(&mut window, "Trancher en objet");
    assert_eq!(*mesh(&window, twin.unwrap()), *before);
    undo(&mut window);
    ready(&mut window);
    change_mask(&mut window, "Trancher et boucher");
    mesh_testing::assert_closed(&mesh(&window, object));
    no_message(&window);
}

#[test]
fn an_ai_copies_a_part_of_a_sculpture_once() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let count = others(&session.window, object).len();
    let change = |command: &str| {
        json!([{
            "action": "sculpt.change",
            "settings": { "command": command, "times": 3, "thickness": 0.5 },
        }])
    };
    let refused = json!({ "label": "Non", "actions": change("sculpt.mask_extract") });
    let error = session.refused("run_actions", refused);
    assert!(error.contains("Protégez"), "{error}");
    run(&mut session, change("sculpt.mask_all"));
    run(&mut session, change("sculpt.mask_extract"));
    let found = others(&session.window, object);
    assert_eq!(found.len(), count + 1);
    let heights = found.iter().map(|it| {
        let mesh = mesh(&session.window, *it);
        let places = mesh.positions().iter();
        places.map(|place| place.y).fold(0.0, f32::max)
    });
    assert!(
        heights
            .into_iter()
            .any(|height| (height - 1.5).abs() < 0.01)
    );
}

/// An image cannot make a group weaker.
#[test]
fn only_the_brushes_that_read_an_image_have_one() {
    let (mut window, _) = open_ball();
    assert!(window.query_by_label("Texture du pinceau").is_some());
    take_brush(&mut window, "Groupe");
    assert!(window.query_by_label("Texture du pinceau").is_none());
}
