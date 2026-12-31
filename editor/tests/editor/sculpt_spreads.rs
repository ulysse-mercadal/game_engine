//! A mask or a group of faces that grows from the place of the mouse.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_areas::{click_tool, move_to, turn_view};
use crate::sculpt_goals::assert_told;
use crate::sculpting::{
    CENTER, PATH, add_ball, assert_drawn, groups, open_ball, protected, ready, stroke,
};
use crate::weights::mesh;
use crate::window::*;
use edit_mesh_types::StoredMesh;
use editor_api::egui::{Key, KeyboardShortcut, Modifiers, Vec2, vec2};
use editor_api::ui_kit::Icon;
use editor_api::{EditorPlugin, EditorRegistrar};
use egui_kittest::kittest::Queryable;
use engine_api::{Assets, Manifest};
use mesh_testing::cube;
use sculpt_editor_types::{CommandKind, CommandMenu, SculptCommand, SculptCommands};
use sculpt_types::SculptEdit;
use serde_json::json;
use std::sync::Arc;

#[test]
fn a_mask_grows_as_far_as_the_mouse_goes() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    click_tool(&mut window, "Étendre");
    window.get_by_label("Garder le masque");
    let masks = [30.0, 90.0].map(|width| {
        stroke(&mut window, Modifiers::NONE, vec2(width, 0.0));
        let after = mesh(&window, object);
        assert_drawn(&window, object);
        undo(&mut window);
        ready(&mut window);
        assert_eq!(*mesh(&window, object), *before);
        protected(&after)
    });
    assert!(masks[0] > 0.0 && masks[1] > masks[0] * 2.0, "{masks:?}");
    no_message(&window);
}

#[test]
fn a_key_makes_a_group_grow_until_a_click() {
    let (mut window, object) = open_ball();
    move_to(&mut window, Modifiers::NONE, Vec2::ZERO, None);
    press(&mut window, Modifiers::SHIFT, Key::W);
    move_to(&mut window, Modifiers::NONE, vec2(40.0, 0.0), None);
    window.run_steps(2);
    assert!(groups(&mesh(&window, object)).iter().all(|it| *it == 0));
    press(&mut window, Modifiers::NONE, Key::Escape);
    ready(&mut window);
    assert!(groups(&mesh(&window, object)).iter().all(|it| *it == 0));
    assert_drawn(&window, object);

    move_to(&mut window, Modifiers::NONE, Vec2::ZERO, None);
    press(&mut window, Modifiers::SHIFT, Key::W);
    move_to(&mut window, Modifiers::NONE, vec2(40.0, 0.0), None);
    window.run_steps(2);
    window.drag_at(CENTER + vec2(60.0, 0.0));
    window.run_steps(2);
    window.drop_at(CENTER + vec2(60.0, 0.0));
    ready(&mut window);
    let after = mesh(&window, object);
    let taken = groups(&after).iter().filter(|it| **it != 0).count();
    assert!(taken > 10 && taken < groups(&after).len() / 2, "{taken}");
    let places = after.positions().iter();
    assert!(places.into_iter().all(|it| it.length() < 1.001));
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn a_key_makes_a_mask_grow_whatever_is_held() {
    let (mut window, object) = open_ball();
    click_tool(&mut window, "Protéger");
    move_to(&mut window, Modifiers::NONE, Vec2::ZERO, None);
    press(&mut window, Modifiers::SHIFT, Key::A);
    window.drag_at(CENTER + vec2(60.0, 0.0));
    window.run_steps(2);
    window.drop_at(CENTER + vec2(60.0, 0.0));
    ready(&mut window);
    assert!(protected(&mesh(&window, object)) > 0.0);
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn an_ai_protects_what_is_around_a_face() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let spread = |reach: f32, face: u32| {
        json!([{ "action": "sculpt.spread", "settings": {
            "spread": "sculpt.spread_mask", "face": face, "reach": reach,
        } }])
    };
    run(&mut session, spread(0.4, 0));
    let some = protected(&mesh(&session.window, object));
    run(&mut session, spread(4.0, 0));
    let all = mesh(&session.window, object);
    assert!(some > 0.0 && some < protected(&all));
    assert_eq!(protected(&all), all.positions().len() as f32);
    let settings = json!({ "label": "Non", "actions": spread(1.0, 1_000_000) });
    let error = session.refused("run_actions", settings);
    assert!(error.contains("cette face"), "{error}");
}

#[test]
fn turning_the_view_does_not_end_what_grows() {
    let (mut window, object) = open_ball();
    move_to(&mut window, Modifiers::NONE, Vec2::ZERO, None);
    press(&mut window, Modifiers::SHIFT, Key::W);
    move_to(&mut window, Modifiers::NONE, vec2(40.0, 0.0), None);
    turn_view(&mut window, vec2(40.0, 0.0), vec2(80.0, 0.0));
    ready(&mut window);
    assert!(groups(&mesh(&window, object)).iter().all(|it| *it == 0));
    move_to(&mut window, Modifiers::NONE, vec2(40.0, 0.0), Some(true));
    move_to(&mut window, Modifiers::NONE, vec2(40.0, 0.0), Some(false));
    ready(&mut window);
    assert!(groups(&mesh(&window, object)).iter().any(|it| *it != 0));
    assert_drawn(&window, object);
    no_message(&window);
}

#[test]
fn a_face_without_a_group_has_no_borders_to_grow_from() {
    let mut session = Session::of(Copy::new(), open());
    let object = add_ball(&mut session.window);
    let spread = |kind: &str, face: usize, reach: f32| {
        json!([{ "action": "sculpt.spread", "settings": {
            "spread": kind, "face": face, "reach": reach,
        } }])
    };
    run(&mut session, spread("sculpt.spread_group", 0, 0.4));
    let before = groups(&mesh(&session.window, object));
    let free = before.iter().position(|group| *group == 0).unwrap();
    let wrong = spread("sculpt.spread_same_group", free, 10.0);
    let settings = json!({ "label": "Non", "actions": wrong });
    let error = session.refused("run_actions", settings);
    assert!(error.contains("aucun groupe"), "{error}");
    assert_eq!(groups(&mesh(&session.window, object)), before);
    run(&mut session, spread("sculpt.spread_same_group", 0, 0.4));
    assert_ne!(groups(&mesh(&session.window, object)), before);
}

#[test]
fn the_mouse_says_that_a_face_has_no_group() {
    let (mut window, object) = open_ball();
    let before = mesh(&window, object);
    move_to(&mut window, Modifiers::NONE, Vec2::ZERO, None);
    press(&mut window, Modifiers::SHIFT | Modifiers::ALT, Key::W);
    ready(&mut window);
    assert_told(&window, "aucun groupe");
    assert_eq!(*mesh(&window, object), *before);
}

/// The face under the mouse is still the one of the mesh before.
#[test]
fn nothing_grows_while_the_surface_is_prepared() {
    let (mut window, object) = open_ball();
    click_tool(&mut window, "Protéger");
    move_to(&mut window, Modifiers::NONE, Vec2::ZERO, None);
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(PATH, StoredMesh(Arc::new(cube())));
    drop(assets);
    press(&mut window, Modifiers::SHIFT, Key::W);
    no_message(&window);
    ready(&mut window);
    assert_eq!(groups(&mesh(&window, object)), [0; 6]);
    no_message(&window);
}

/// Protects everything as much as the tolerance.
struct Tolerant;

impl EditorPlugin for Tolerant {
    fn manifest(&self) -> Manifest {
        Manifest::new("test.tolerant", "1.0.0")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        let menu = CommandMenu {
            id: "test.tolerant",
            label: "Tolerant",
            icon: Icon::Plugin,
            order: -100,
        };
        let command = SculptCommand::new(
            "test.tolerant",
            "Protect as tolerated",
            menu,
            CommandKind::New,
            |input| Ok(SculptEdit::Mask(vec![input.tolerance; input.mask.len()])),
        );
        registrar.provide::<SculptCommands>(Box::new(SculptCommand {
            uses_tolerance: true,
            ..command.with(KeyboardShortcut::new(Modifiers::NONE, Key::F9))
        }));
    }
}

#[test]
fn a_shortcut_does_the_same_as_its_menu() {
    let (mut window, object) = open_ball();
    let editor = window.state_mut();
    editor
        .install(Vec::new(), vec![Box::new(Tolerant)])
        .unwrap();
    window.run_steps(2);
    open_tab(&mut window, "Masque");
    let folds = window.get_all_by_label("Créer depuis");
    let first = folds.min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    first.unwrap().click();
    window.run_steps(3);
    write_number(&mut window, "Tolérance", "0.8");
    move_to(&mut window, Modifiers::NONE, Vec2::ZERO, None);
    press(&mut window, Modifiers::NONE, Key::F9);
    ready(&mut window);
    let after = mesh(&window, object);
    let mean = protected(&after) / after.positions().len() as f32;
    assert!((mean - 0.8).abs() < 1e-3, "{mean}");
    no_message(&window);
}
