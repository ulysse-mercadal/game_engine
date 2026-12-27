//! A mask or a group of faces that grows from the place of the mouse.

use crate::assistant::{Session, run};
use crate::scenes::Copy;
use crate::sculpt_areas::{click_tool, move_to};
use crate::sculpting::{
    CENTER, add_ball, assert_drawn, groups, open_ball, protected, ready, stroke,
};
use crate::weights::mesh;
use crate::window::*;
use editor_api::egui::{Key, Modifiers, Vec2, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::json;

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
