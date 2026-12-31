//! Brushes that bring a sculpture to another surface.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_filters::take_filter;
use crate::sculpting::{add_ball, assert_drawn, open_ball, ready, stroke, take_brush};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::EditMesh;
use editor_api::egui::{Modifiers, vec2};
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_types::{DrawnMeshes, Hidden, Mesh, MeshInstance, Transform};
use serde_json::json;

/// Where the ball is.
const BALL: Vec3 = Vec3::new(0.0, 40.0, 0.0);

/// Adds a box that cannot be edited.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `place` - Where its middle is.
/// * `size` - Its size.
fn add_box(window: &mut Window, place: Vec3, size: Vec3) {
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    let name = "tests/box.mesh".to_owned();
    assets.insert(&name, Mesh::cuboid(size));
    drop(assets);
    let shown = MeshInstance {
        mesh: name,
        material: String::new(),
    };
    world.spawn((shown, Transform::at(place))).unwrap();
    window.run_steps(2);
}

/// Hides all that is drawn but an object.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - The object.
pub fn hide_others(window: &mut Window, object: Entity) {
    let world = window.state_mut().world_mut();
    let instances = world.query::<(Entity, &MeshInstance)>();
    let mut all: Vec<_> = instances.iter().map(|(entity, _)| entity).collect();
    let computed = world.query::<(Entity, &DrawnMeshes)>();
    all.extend(computed.iter().map(|(entity, _)| entity));
    drop((instances, computed));
    for entity in all.into_iter().filter(|entity| *entity != object) {
        world.insert(entity, Hidden).unwrap();
    }
}

/// How far the vertices of the ball are from its middle: the closest and the farthest one.
///
/// # Arguments
///
/// * `mesh` - The ball.
fn reach(mesh: &EditMesh) -> [f32; 2] {
    let all = mesh.positions().iter().map(|place| place.length());
    all.fold([f32::MAX, 0.0], |[low, high], it| {
        [low.min(it), high.max(it)]
    })
}

/// Cuts the faces of the ball, and pulls some of the new ones.
///
/// # Arguments
///
/// * `window` - The window of the editor.
fn add_details(window: &mut Window) {
    open_tab(window, "Maillage");
    click(window, "Subdiviser");
    ready(window);
    take_brush(window, "Dessiner");
    stroke(window, Modifiers::NONE, vec2(60.0, 0.0));
}

/// How long the details of the ball are together.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `object` - The ball.
fn details(window: &Window, object: Entity) -> f32 {
    let mesh = mesh(window, object);
    let offsets = mesh.relief().unwrap().offsets(1);
    offsets.iter().map(|offset| offset.length()).sum()
}

/// Checks the last message that the user got.
///
/// # Arguments
///
/// * `window` - The window of the editor.
/// * `expected` - A part of it.
pub fn assert_told(window: &Window, expected: &str) {
    let last = window.state().messages().iter().last();
    let text = last.map_or("", |message| &message.text);
    assert!(text.contains(expected), "{text}");
}

#[test]
fn a_brush_lays_the_surface_on_another_object() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    hide_others(&mut window, object);
    take_brush(&mut window, "Projeter sur les objets");
    stroke(&mut window, Modifiers::NONE, vec2(40.0, 0.0));
    assert_eq!(*mesh(&window, object), *before);
    assert_told(&window, "Un autre objet doit être visible");

    add_box(&mut window, BALL, Vec3::splat(3.0));
    stroke(&mut window, Modifiers::NONE, vec2(40.0, 0.0));
    let after = mesh(&window, object);
    assert!(reach(&after)[1] > 1.2);
    let farthest = after.positions().iter().map(|it| it.abs().max_element());
    assert!(farthest.fold(0.0, f32::max) < 1.501);
    assert_drawn(&window, object);
    undo(&mut window);
    ready(&mut window);
    assert_eq!(*mesh(&window, object), *before);
}

#[test]
fn an_ai_chooses_the_way_to_the_other_objects() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    add_box(
        &mut session.window,
        BALL + Vec3::Y * 1.3,
        Vec3::new(4.0, 0.2, 4.0),
    );
    let points = vec![[0.0, 41.0, 0.0]; 30];
    for way in 0..3 {
        let project = json!([{ "action": "sculpt.sculpt", "settings": {
            "brush": "sculpt.project", "points": points, "radius": 0.4, "strength": 1.0,
            "eye": [0.0, 60.0, 0.0], "own": [way as f32],
        } }]);
        run(&mut session, project);
        let [low, high] = reach(&mesh(&session.window, object));
        assert!(low > 0.99 && (1.18..1.201).contains(&high), "{low} {high}");
        undo(&mut session.window);
        ready(&mut session.window);
    }
}

#[test]
fn a_brush_and_a_filter_erase_the_details_of_the_levels() {
    let (mut window, object) = open_ball();
    take_brush(&mut window, "Effacer le relief");
    stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
    assert_told(
        &window,
        "Le maillage doit avoir plusieurs niveaux de détail",
    );

    add_details(&mut window);
    let start = details(&window, object);
    assert!(start > 0.0);
    take_brush(&mut window, "Effacer le relief");
    for _ in 0..3 {
        stroke(&mut window, Modifiers::NONE, vec2(60.0, 0.0));
    }
    let erased = details(&window, object);
    assert!(erased < start * 0.8, "{erased} {start}");
    for _ in 0..3 {
        undo(&mut window);
    }
    ready(&mut window);
    assert_eq!(details(&window, object), start);

    open_tab(&mut window, "Pinceau");
    take_filter(&mut window, "Effacer le relief");
    stroke(&mut window, Modifiers::NONE, vec2(400.0, 0.0));
    assert!(details(&window, object) < start * 1e-3);
}

#[test]
fn a_brush_drags_the_details_of_the_levels_along() {
    let (mut window, object) = open_ball();
    add_details(&mut window);
    let before = mesh(&window, object);
    take_brush(&mut window, "Étaler le relief");
    stroke(&mut window, Modifiers::NONE, vec2(0.0, 80.0));
    let after = mesh(&window, object);
    assert_eq!(after.positions(), before.positions());
    let [before, after] = [before, after].map(|mesh| mesh.relief().unwrap().offsets(1).to_vec());
    let is_new = |(old, new): (&Vec3, &Vec3)| old.length() < 1e-4 && new.length() > 1e-3;
    assert!(before.iter().zip(&after).any(is_new));
    no_message(&window);
}
