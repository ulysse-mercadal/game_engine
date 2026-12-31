use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use engine_api::ecs::Entity;
use glam::{Vec3, Vec4};
use light_types::PointLight;
use scene_types::{Layer, Name, Transform};

/// A window with one selected object for each of these lists.
///
/// # Arguments
///
/// * `all` - The numbers of the list of each object.
fn open_with_lists<const N: usize>(all: [&[f32]; N]) -> (Window, [Entity; N]) {
    let mut window = open_with(TestPlugin, TestPanels::default());
    let world = window.state_mut().world_mut();
    let objects = all.map(|numbers| {
        let lists = Lists {
            numbers: numbers.to_vec(),
            ..Lists::default()
        };
        world.spawn(lists).unwrap()
    });
    window.run_steps(2);
    window.state_mut().selection().select_all(objects);
    window.run_steps(3);
    (window, objects)
}

/// The lists of an object.
///
/// # Arguments
///
/// * `window` - The window.
/// * `entity` - The object.
fn lists(window: &Window, entity: Entity) -> Lists {
    let world = window.state().world();
    world.get::<Lists>(entity).unwrap().clone()
}

#[test]
fn items_are_added_and_removed() {
    let (mut window, [object]) = open_with_lists([&[1.0, 2.0]]);
    click(&mut window, "Ajouter à Numbers");
    assert_eq!(lists(&window, object).numbers, [1.0, 2.0, 0.0]);
    write_number(&mut window, "2", "5");
    click(&mut window, "Retirer Numbers 0");
    assert_eq!(lists(&window, object).numbers, [2.0, 5.0]);
    undo(&mut window);
    assert_eq!(lists(&window, object).numbers, [1.0, 2.0, 5.0]);
    click(&mut window, "Rétablir Numbers");
    assert!(lists(&window, object).numbers.is_empty());
    no_message(&window);
}

#[test]
fn an_item_moves_with_its_handle() {
    let (mut window, [object]) = open_with_lists([&[1.0, 2.0, 3.0]]);
    let handle = |window: &Window, index: usize| {
        let name = format!("Déplacer Numbers {index}");
        let handle = window.get_by_role_and_label(Role::Button, &name);
        handle.rect().center()
    };
    let start = handle(&window, 0);
    let end = handle(&window, 2) + Vec2::new(0.0, 4.0);
    window.hover_at(start);
    window.drag_at(start);
    window.run_steps(1);
    window.hover_at(end);
    window.run_steps(2);
    assert_eq!(lists(&window, object).numbers, [1.0, 2.0, 3.0]);
    window.drop_at(end);
    window.run_steps(3);
    assert_eq!(lists(&window, object).numbers, [2.0, 3.0, 1.0]);
    undo(&mut window);
    assert_eq!(lists(&window, object).numbers, [1.0, 2.0, 3.0]);
}

#[test]
fn an_item_moves_with_the_keyboard() {
    let (mut window, [object]) = open_with_lists([&[1.0, 2.0, 3.0]]);
    let handle = window.get_by_role_and_label(Role::Button, "Déplacer Numbers 0");
    handle.focus();
    window.run_steps(2);
    press(&mut window, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(lists(&window, object).numbers, [2.0, 1.0, 3.0]);
    press(&mut window, Modifiers::NONE, Key::ArrowDown);
    press(&mut window, Modifiers::NONE, Key::ArrowDown);
    assert_eq!(lists(&window, object).numbers, [2.0, 3.0, 1.0]);
    press(&mut window, Modifiers::NONE, Key::ArrowUp);
    assert_eq!(lists(&window, object).numbers, [2.0, 1.0, 3.0]);
}

#[test]
fn several_lists_keep_their_own_items() {
    let (mut window, [short, long]) = open_with_lists([&[1.0], &[2.0, 3.0]]);
    click(&mut window, "Retirer Numbers 1");
    assert_eq!(lists(&window, short).numbers, [1.0]);
    assert_eq!(lists(&window, long).numbers, [2.0]);
    click(&mut window, "Ajouter à Numbers");
    assert_eq!(lists(&window, short).numbers, [1.0, 0.0]);
    assert_eq!(lists(&window, long).numbers, [2.0, 0.0]);
    no_message(&window);
}

#[test]
fn a_variant_with_fields_can_be_chosen() {
    let (mut window, [object]) = open_with_lists([&[]]);
    click(&mut window, "Ajouter à Paints");
    window.get_by_role_and_label(Role::ComboBox, "0").click();
    window.run_steps(3);
    click(&mut window, "Mix");
    assert_eq!(lists(&window, object).paints, [Paint::Mix(0, 0)]);
    no_message(&window);
}

/// The new item is an object of the scene, that the user can then change.
#[test]
fn an_object_is_added_to_a_list() {
    let (mut window, [object]) = open_with_lists([&[]]);
    click(&mut window, "Ajouter à Links");
    let links = lists(&window, object).links;
    assert_eq!(links.len(), 1);
    assert!(window.state().world().has::<Name>(links[0]));
    choose_in(&mut window, "0", "Lamp");
    let lamp = find(window.state().world(), "Lamp");
    assert_eq!(lists(&window, object).links, [lamp]);
    no_message(&window);
}

/// Only the lights that have no temperature get one. Once they all have the same, the box turns
/// them all off.
#[test]
fn a_mixed_option_is_turned_on_for_every_object() {
    let mut window = open();
    let mut open_group = true;
    for (before, after) in [
        ([Some(3000.0), Some(6500.0)], [Some(3000.0), Some(6500.0)]),
        ([None, Some(3000.0)], [Some(3000.0); 2]),
        ([Some(3000.0), None], [Some(3000.0), Some(6500.0)]),
        ([Some(3000.0); 2], [None; 2]),
    ] {
        let world = window.state_mut().world_mut();
        let lamps = before.map(|temperature| {
            let light = PointLight {
                temperature,
                ..PointLight::default()
            };
            world.spawn((Transform::default(), light)).unwrap()
        });
        window.run_steps(2);
        window.state_mut().selection().select_all(lamps);
        window.run_steps(3);
        if std::mem::take(&mut open_group) {
            click(&mut window, "Source");
        }
        click_box(&mut window, "Température");
        let found = lamps.map(|lamp| light_of(&window, lamp).temperature);
        assert_eq!(found, after, "{before:?}");
    }
    no_message(&window);
}

#[test]
fn a_linked_scale_keeps_its_proportions() {
    let mut window = open();
    let world = window.state_mut().world_mut();
    let objects = [Vec3::new(1.0, 2.0, 4.0), Vec3::ONE].map(|scale| {
        let place = Transform {
            scale,
            ..Transform::default()
        };
        world.spawn(place).unwrap()
    });
    window.run_steps(2);
    window.state_mut().selection().select_all(objects);
    window.run_steps(3);
    let scales = |window: &Window| {
        let world = window.state().world();
        objects.map(|object| world.get::<Transform>(object).unwrap().scale)
    };
    click(&mut window, "Garder les proportions");
    write_number(&mut window, "Échelle X", "0");
    assert_eq!(scales(&window), [Vec3::ZERO; 2]);
    write_number(&mut window, "Échelle X", "3");
    assert_eq!(
        scales(&window),
        [Vec3::new(3.0, 6.0, 12.0), Vec3::splat(3.0)]
    );
    click(&mut window, "Garder les proportions");
    write_number(&mut window, "Échelle Y", "1");
    assert_eq!(scales(&window)[0], Vec3::new(3.0, 1.0, 12.0));
    no_message(&window);
}

#[test]
fn a_temperature_starts_at_the_light_of_the_day() {
    let mut window = open();
    let lamp = find(window.state().world(), "Lamp");
    click(&mut window, "Lamp");
    click(&mut window, "Source");
    click_box(&mut window, "Température");
    let world = window.state().world();
    let light = world.get::<PointLight>(lamp).unwrap();
    assert_eq!(light.temperature, Some(6500.0));
    no_message(&window);
}

#[test]
fn an_object_goes_to_a_new_layer_and_back() {
    let mut window = open();
    let crates = find(window.state().world(), "Crates");
    let layer = |window: &Window| {
        let world = window.state().world();
        world.get::<Layer>(crates).map(|layer| layer.0.clone())
    };
    let choose = |window: &mut Window, name: &str| {
        let list = window.get_by_role_and_label(Role::ComboBox, "Calque");
        list.click();
        window.run_steps(3);
        click(window, name);
    };
    click(&mut window, "Crates");
    choose(&mut window, "Nouveau calque…");
    type_text(&mut window, "Décor");
    press(&mut window, Modifiers::NONE, Key::Enter);
    assert_eq!(layer(&window).as_deref(), Some("Décor"));
    choose(&mut window, "Défaut");
    assert_eq!(layer(&window).as_deref(), Some(""));
    choose(&mut window, "Comme le parent");
    assert_eq!(layer(&window), None);
    undo(&mut window);
    undo(&mut window);
    undo(&mut window);
    assert_eq!(layer(&window), None);
    no_message(&window);
}

#[test]
fn a_light_is_limited_to_a_layer() {
    let mut window = open();
    let world = window.state_mut().world_mut();
    world.spawn(Layer("Décor".to_owned())).unwrap();
    let lamp = find(world, "Lamp");
    click(&mut window, "Lamp");
    click(&mut window, "Ajouter à Calques éclairés");
    window.get_by_role_and_label(Role::ComboBox, "0").click();
    window.run_steps(3);
    click(&mut window, "Décor");
    let world = window.state().world();
    assert_eq!(world.get::<PointLight>(lamp).unwrap().layers, ["Décor"]);
    no_message(&window);
}

#[test]
fn a_group_stays_open_for_the_next_object() {
    let mut window = open();
    let light = PointLight::default();
    let name = Name("Other".to_owned());
    let world = window.state_mut().world_mut();
    let other = world.spawn((name, Transform::default(), light)).unwrap();
    click(&mut window, "Lamp");
    let radius = |window: &Window| {
        let field = window.query_by_role_and_label(Role::SpinButton, "Rayon");
        field.is_some()
    };
    assert!(!radius(&window), "it starts closed");
    click(&mut window, "Source");
    write_number(&mut window, "Rayon", "0.5");
    window.state_mut().selection().select(other);
    window.run_steps(3);
    assert!(radius(&window));
    click(&mut window, "Source");
    click(&mut window, "Lamp");
    assert!(!radius(&window));
    let lamp = find(window.state().world(), "Lamp");
    assert_eq!(light_of(&window, lamp).radius, 0.5);
    no_message(&window);
}

#[test]
fn components_have_a_name_in_the_language_of_the_user() {
    let mut window = open();
    click(&mut window, "Lamp");
    for name in ["Placement", "Lumière ponctuelle"] {
        assert!(is_shown(&window, name), "{name}");
    }
    assert!(!is_shown(&window, "PointLight"));
    no_message(&window);
}

/// What the title of the fields of [`Grouped`] says while it is closed.
///
/// # Arguments
///
/// * `window` - The window.
fn together(window: &Window) -> Option<String> {
    let title = window.get_by_role_and_label(Role::Button, "Together");
    title.value()
}

#[test]
fn a_closed_group_tells_what_is_inside() {
    let mut window = open_with(TestPlugin, TestPanels::default());
    let grouped = [Paint::Mix(1, 2), Paint::None].map(|paint| Grouped {
        paint,
        place: Vec4::new(1.0, 2.0, 3.0, 4.0),
        pick: "id_1".to_owned(),
    });
    let world = window.state_mut().world_mut();
    let objects = grouped.map(|grouped| world.spawn(grouped).unwrap());
    window.state_mut().selection().select(objects[0]);
    window.run_steps(3);
    let text = "Mix · 1.00, 2.00, 3.00, 4.00 · First";
    assert_eq!(together(&window).as_deref(), Some(text));
    window.state_mut().selection().select_all(objects);
    window.run_steps(3);
    let text = "— · 1.00, 2.00, 3.00, 4.00 · First";
    assert_eq!(together(&window).as_deref(), Some(text));
    no_message(&window);
}

#[test]
fn two_values_of_the_same_type_open_one_by_one() {
    let panels = TestPanels::default();
    panels.0.lock().unwrap().values = 2;
    let mut window = open_with(TestPlugin, panels);
    open_tab(&mut window, "Test");
    let title = window.get_all_by_role_and_label(Role::Button, "Together");
    title.last().expect("there are two").click();
    window.run_steps(3);
    let titles = window.get_all_by_role_and_label(Role::Button, "Together");
    let are_closed: Vec<_> = titles.map(|title| title.value().is_some()).collect();
    assert_eq!(are_closed, [true, false]);
    no_message(&window);
}
