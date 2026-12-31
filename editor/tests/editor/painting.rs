//! Textures painted in the workspace "Texture".

use crate::scenes::Copy;
use crate::texture_coordinates::{editor_of, mesh, squares};
use crate::window::*;
use edit_mesh_types::{Domain, names};
use editor_api::egui::accesskit::{Role, Toggled};
use editor_api::egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Assets, Tasks};
use glam::{Affine3A, Vec3};
use scene_types::{Image, Material, Mesh, MeshInstance, Transform};
use skeleton_types::{Binding, Bone, Influence, Influences, SkeletonBone, Skin};

const TEXTURE: &str = "Texture";

/// The texture of an object that fills the middle of the view. F brings the view to the object.
///
/// # Arguments
///
/// * `copy` - The copy of the project to open.
fn open_texture(copy: &Copy) -> (Window, Entity) {
    let mut window = copy.open();
    let object = find(window.state().world(), "Top");
    window.state_mut().selection().select(object);
    window.run_steps(2);
    window.hover_at(pos2(700.0, 400.0));
    press(&mut window, Modifiers::NONE, Key::F);
    open_workspace(&mut window, TEXTURE);
    click(&mut window, "Créer la texture");
    (window, object)
}

/// The name of the image that an object shows.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `object` - The object to look at.
fn image_name(window: &Window, object: Entity) -> String {
    let world = window.state().world();
    let material = world.get::<MeshInstance>(object).unwrap().material.clone();
    let assets = world.resource::<Assets>().unwrap();
    let material = assets.get::<Material>(&material).unwrap();
    material.images.color.clone().expect("it was created")
}

/// The bytes of the image that an object shows.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `object` - The object to look at.
fn pixels(window: &Window, object: Entity) -> Vec<u8> {
    let name = image_name(window, object);
    let assets = window.state().world().resource::<Assets>().unwrap();
    assets.get::<Image>(&name).unwrap().pixels().to_vec()
}

/// How many pixels are not the same.
///
/// # Arguments
///
/// * `before` - The bytes of the image.
/// * `after` - The bytes of the image, later.
fn changed(before: &[u8], after: &[u8]) -> usize {
    let pixels = before.chunks(4).zip(after.chunks(4));
    pixels.filter(|(before, after)| before != after).count()
}

/// Draws a line, slowly.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `from` - Where the button goes down.
/// * `to` - Where the button goes up.
fn drag(window: &mut Window, from: Pos2, to: Pos2) {
    window.hover_at(from);
    window.run_steps(1);
    window.drag_at(from);
    window.run_steps(1);
    for step in 1..=5 {
        window.hover_at(from.lerp(to, step as f32 / 5.0));
        window.run_steps(1);
    }
    window.drop_at(to);
    window.run_steps(3);
}

/// Where a panel is, from the tab above it.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `title` - The text of the tab.
fn below_tab(window: &Window, title: &str) -> Pos2 {
    let tab: Rect = window.get_by_role_and_label(Role::Tab, title).rect();
    tab.left_bottom() + vec2(200.0, 330.0)
}

#[test]
fn a_stroke_on_the_model_changes_its_texture_and_is_undone_at_once() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    let center = below_tab(&window, "Scène") + vec2(80.0, 0.0);
    drag(&mut window, center, center + vec2(40.0, 10.0));
    let after = pixels(&window, object);
    assert!(changed(&before, &after) > 10);
    undo(&mut window);
    assert_eq!(changed(&before, &pixels(&window, object)), 0);
    redo(&mut window);
    assert_eq!(changed(&after, &pixels(&window, object)), 0);

    press(&mut window, Modifiers::COMMAND, Key::S);
    let name = image_name(&window, object);
    no_message(&window);
    let file = std::fs::read(copy.0.path().join(name)).unwrap();
    let saved = image::load_from_memory(&file).unwrap().to_rgba8();
    assert_eq!(changed(&after, saved.as_raw()), 0);
}

/// A bone holds the whole model, and takes it out of the view.
#[test]
fn a_model_is_painted_where_its_bones_put_it() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    let center = below_tab(&window, "Scène") + vec2(80.0, 0.0);
    let name = "holder".to_owned();
    let world = window.state_mut().world_mut();
    let mesh = world.get::<MeshInstance>(object).unwrap().mesh.clone();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    let shape = assets.get::<Mesh>(&mesh).unwrap();
    let pulls = vec![Influence::new([(0, 1.0)]); shape.vertices().len()];
    let influences = Influences::new(shape, pulls).unwrap();
    assets.insert(&mesh, influences);
    drop(assets);
    let bones = vec![SkeletonBone {
        name: name.clone(),
        from_mesh: Affine3A::IDENTITY,
    }];
    world.insert(object, Skin::default()).unwrap();
    world.insert(object, Binding { bones }).unwrap();
    let away = Transform::at(Vec3::X * 100.0);
    let bone = world.spawn((Bone { name }, away, ChildOf(object))).unwrap();
    window.run_steps(3);
    drag(&mut window, center, center + vec2(40.0, 10.0));
    assert_eq!(changed(&before, &pixels(&window, object)), 0);

    let world = window.state_mut().world_mut();
    world.insert(bone, Transform::default()).unwrap();
    window.run_steps(3);
    drag(&mut window, center, center + vec2(40.0, 10.0));
    assert!(changed(&before, &pixels(&window, object)) > 10);
    no_message(&window);
}

/// The brush that fills changes all that has the same color as the corner.
#[test]
fn the_image_can_be_painted_flat() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    let center = below_tab(&window, "Image");
    drag(&mut window, center, center + vec2(30.0, 0.0));
    let after = pixels(&window, object);
    assert!(changed(&before, &after) > 10);
    click(&mut window, "Remplir");
    let corner = center - vec2(0.0, 100.0);
    drag(&mut window, corner, corner);
    assert!(changed(&after, &pixels(&window, object)) > 0);
    no_message(&window);
}

/// What is undone then is the creation of the texture.
#[test]
fn escape_takes_back_a_stroke() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    let center = below_tab(&window, "Image");
    window.hover_at(center);
    window.run_steps(1);
    window.drag_at(center);
    window.run_steps(2);
    assert!(changed(&before, &pixels(&window, object)) > 0);
    press(&mut window, Modifiers::NONE, Key::Escape);
    window.hover_at(center + vec2(20.0, 0.0));
    window.run_steps(2);
    assert_eq!(changed(&before, &pixels(&window, object)), 0);
    window.drop_at(center);
    window.run_steps(2);
    assert_eq!(changed(&before, &pixels(&window, object)), 0);
    undo(&mut window);
    window.get_by_role_and_label(Role::Button, "Créer la texture");
}

/// Neither the creation of the texture nor half of the stroke is taken back.
#[test]
fn a_stroke_goes_on_with_its_brush_whatever_keys_are_pressed() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    let center = below_tab(&window, "Image");
    window.hover_at(center);
    window.run_steps(1);
    window.drag_at(center);
    window.run_steps(2);
    let first = pixels(&window, object);
    assert!(changed(&before, &first) > 0);
    undo(&mut window);
    assert_eq!(changed(&first, &pixels(&window, object)), 0);
    window.hover_at(center + vec2(30.0, 0.0));
    window.run_steps(1);
    window.drop_at(center + vec2(30.0, 0.0));
    window.run_steps(3);
    assert!(changed(&first, &pixels(&window, object)) > 0);
    undo(&mut window);
    assert_eq!(changed(&before, &pixels(&window, object)), 0);
}

#[test]
fn nothing_is_painted_while_the_game_runs() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    click(&mut window, "Lancer");
    let center = below_tab(&window, "Image");
    drag(&mut window, center, center + vec2(30.0, 0.0));
    assert_eq!(changed(&before, &pixels(&window, object)), 0);
}

#[test]
fn the_brush_is_resized_with_the_keyboard() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let center = below_tab(&window, "Image");
    let before = pixels(&window, object);
    let radius = |window: &Window| {
        let field = window.get_by_role_and_label(Role::SpinButton, "Rayon");
        field.value().unwrap()
    };
    assert_eq!(radius(&window), "25");
    window.hover_at(center);
    press(&mut window, Modifiers::NONE, Key::F);
    window.hover_at(center + vec2(15.0, 0.0));
    window.run_steps(2);
    assert_eq!(radius(&window), "40");
    click_at(&mut window, center + vec2(15.0, 0.0));
    window.hover_at(center);
    window.run_steps(2);
    assert_eq!(radius(&window), "40");
    press(&mut window, Modifiers::NONE, Key::F);
    window.hover_at(center + vec2(15.0, 0.0));
    window.run_steps(1);
    press(&mut window, Modifiers::NONE, Key::Escape);
    assert_eq!(radius(&window), "40");
    assert_eq!(changed(&before, &pixels(&window, object)), 0);
}

/// What is undone in the end is the creation of the texture.
#[test]
fn the_click_that_ends_the_size_does_not_paint_in_the_other_panel() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    let view = below_tab(&window, "Scène") + vec2(80.0, 0.0);
    let image = below_tab(&window, "Image");
    for [from, to] in [[view, image], [image, view]] {
        window.hover_at(from);
        window.run_steps(2);
        press(&mut window, Modifiers::NONE, Key::F);
        window.hover_at(to);
        window.run_steps(2);
        click_at(&mut window, to);
        let painted = changed(&before, &pixels(&window, object));
        assert_eq!(painted, 0, "from {from} to {to}");
    }
    undo(&mut window);
    window.get_by_role_and_label(Role::Button, "Créer la texture");
}

/// A level that is taken is not a color, and a color is not a level.
#[test]
fn what_is_taken_under_the_mouse_is_only_for_what_is_painted() {
    let copy = Copy::new();
    let (mut window, _) = open_texture(&copy);
    let value = |window: &Window, role: Role, label: &str| {
        let field = window.get_by_role_and_label(role, label);
        field.value().unwrap()
    };
    let color = value(&window, Role::TextInput, "Couleur");
    let view = below_tab(&window, "Scène") + vec2(80.0, 0.0);
    choose_in(&mut window, "À peindre", "Rugosité");
    click(&mut window, "Créer la texture");
    let level = value(&window, Role::SpinButton, "Valeur");
    window.hover_at(view);
    window.run_steps(2);
    press(&mut window, Modifiers::SHIFT, Key::X);
    window.run_steps(2);
    let taken = value(&window, Role::SpinButton, "Valeur");
    assert_ne!(taken, level);
    choose_in(&mut window, "À peindre", "Couleur");
    assert_eq!(value(&window, Role::TextInput, "Couleur"), color);
    window.hover_at(view);
    window.run_steps(2);
    press(&mut window, Modifiers::SHIFT, Key::X);
    window.run_steps(2);
    assert_ne!(value(&window, Role::TextInput, "Couleur"), color);
    choose_in(&mut window, "À peindre", "Rugosité");
    assert_eq!(value(&window, Role::SpinButton, "Valeur"), taken);
}

#[test]
fn the_other_color_can_be_written_then_swapped() {
    let copy = Copy::new();
    let (mut window, _) = open_texture(&copy);
    let other = "Choisir la couleur : Autre couleur";
    window.get_by_role_and_label(Role::ColorWell, other).click();
    window.run_steps(3);
    write(&mut window, "Autre couleur", "#12AB34");
    press(&mut window, Modifiers::NONE, Key::Enter);
    press(&mut window, Modifiers::NONE, Key::Escape);
    click(&mut window, "Échanger");
    let field = window.get_by_role_and_label(Role::TextInput, "Couleur");
    assert_eq!(field.value().as_deref(), Some("#12AB34"));
    no_message(&window);
}

#[test]
fn a_swap_accepts_the_other_color_that_is_being_written() {
    let copy = Copy::new();
    let (mut window, _) = open_texture(&copy);
    let other = "Choisir la couleur : Autre couleur";
    window.get_by_role_and_label(Role::ColorWell, other).click();
    window.run_steps(3);
    write(&mut window, "Autre couleur", "#12AB34");
    let swap = window
        .get_by_role_and_label(Role::Button, "Échanger")
        .rect();
    click_at(&mut window, swap.center());
    let field = window.get_by_role_and_label(Role::TextInput, "Couleur");
    assert_eq!(field.value().as_deref(), Some("#12AB34"));
    no_message(&window);
}

#[test]
fn each_axis_of_the_symmetry_has_its_own_button() {
    let copy = Copy::new();
    let (mut window, _) = open_texture(&copy);
    click_box(&mut window, "Symétrie Y");
    let are_on = ["X", "Y", "Z"].map(|axis| {
        let label = format!("Symétrie {axis}");
        let axis = window.get_by_role_and_label(Role::CheckBox, &label);
        axis.accesskit_node().toggled() == Some(Toggled::True)
    });
    assert_eq!(are_on, [false, true, false]);
    no_message(&window);
}

/// The color of the crates has a relief, but nothing for how rough they are. The crates are rough
/// at 0.7, and not metallic.
#[test]
fn a_part_of_the_material_without_an_image_gets_one() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    choose_in(&mut window, "À peindre", "Rugosité");
    click(&mut window, "Créer la texture");
    write_number(&mut window, "Valeur", "1");
    let center = below_tab(&window, "Image");
    drag(&mut window, center, center);
    let world = window.state().world();
    let material = world.get::<MeshInstance>(object).unwrap().material.clone();
    let assets = world.resource::<Assets>().unwrap();
    let material = assets.get::<Material>(&material).unwrap();
    let name = material.images.roughness_metallic.as_ref().unwrap();
    let image = assets.get::<Image>(name).unwrap();
    assert_eq!(image.size(), [1024, 1024]);
    let pixels = image.pixels().chunks(4);
    let first = pixels.clone().next().unwrap();
    assert_eq!(first, [255, 179, 0, 255]);
    let painted = pixels.filter(|pixel| *pixel != first);
    let painted: Vec<_> = painted.collect();
    assert!(painted.len() > 100);
    assert!(
        painted
            .iter()
            .all(|it| it[1] > 179 && it[2] == 0 && it[0] == 255)
    );
}

/// Both crates have the material that gets a texture.
#[test]
fn a_new_texture_keeps_the_selection() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    window.run_steps(2);
    assert_eq!(window.state_mut().selection().entities(), [object]);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    window.run_steps(2);
    assert_eq!(window.state_mut().selection().entities(), [object]);
    no_message(&window);
}

/// One crate is in the middle, and the other one at the bottom left.
#[test]
fn a_click_on_another_object_selects_it() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    let main = |window: &mut Window| window.state_mut().selection().main();
    let first = main(&mut window);
    let center = below_tab(&window, "Scène");
    for place in [vec2(80.0, 0.0), vec2(-110.0, 260.0)] {
        window.hover_at(center + place);
        window.run_steps(2);
        let hovered = window.state_mut().selection().hovered();
        if hovered.is_some() && hovered != first {
            click_at(&mut window, center + place);
        }
    }
    assert_ne!(main(&mut window), first);
    assert_eq!(changed(&before, &pixels(&window, object)), 0);
}

/// A new texture would replace what the user can still repair.
#[test]
fn a_material_that_cannot_be_read_is_left_alone() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    press(&mut window, Modifiers::COMMAND, Key::S);
    let world = window.state().world();
    let material = world.get::<MeshInstance>(object).unwrap().material.clone();
    drop(window);
    std::fs::write(copy.0.path().join(&material), "{ broken").unwrap();

    let mut window = copy.open();
    let object = {
        let objects = window.state().world().query::<(Entity, &MeshInstance)>();
        let mut objects = objects.iter();
        let found = objects.find(|(_, it)| it.material == material);
        found.expect("it was saved").0
    };
    window.state_mut().selection().select(object);
    open_workspace(&mut window, TEXTURE);
    let create = window.query_by_role_and_label(Role::Button, "Créer la texture");
    assert!(create.is_none());
}

/// Waits for what is computed in the background.
///
/// # Arguments
///
/// * `window` - The editor.
fn settle(window: &mut Window) {
    window.run_steps(2);
    window.state().world().resource::<Tasks>().unwrap().wait();
    window.run_steps(3);
}

/// The first two squares have one material, and the others another. The object is in front of the
/// crates, and the stroke goes over both materials.
#[test]
fn a_mesh_that_can_be_edited_is_painted_one_material_at_a_time() {
    let copy = Copy::new();
    let mut squares = squares();
    squares.set_materials(vec![String::new(), String::new()]);
    squares
        .values_mut(Domain::Face, names::MATERIAL)
        .copy_from_slice(&[0, 0, 1, 1]);
    let (editor, _) = editor_of(&copy.project(), squares);
    let mut window = window(editor);
    settle(&mut window);
    window.hover_at(pos2(700.0, 400.0));
    press(&mut window, Modifiers::NONE, Key::F);
    open_workspace(&mut window, TEXTURE);
    let materials = |window: &Window| mesh(window).materials().to_vec();
    click(&mut window, "Créer la texture");
    settle(&mut window);
    assert_eq!(materials(&window), ["materials/Material.material", ""]);
    choose_in(&mut window, "Matériau", "2.");
    click(&mut window, "Créer la texture");
    settle(&mut window);
    let expected = [
        "materials/Material.material",
        "materials/Material 2.material",
    ];
    assert_eq!(materials(&window), expected);

    let images = |window: &Window| {
        let assets = window.state().world().resource::<Assets>().unwrap();
        expected.map(|name| {
            let image = assets.get::<Material>(name).unwrap().images.color.clone();
            assets
                .get::<Image>(&image.unwrap())
                .unwrap()
                .pixels()
                .to_vec()
        })
    };
    let before = images(&window);
    drag(&mut window, pos2(760.0, 480.0), pos2(780.0, 640.0));
    let after = images(&window);
    assert_eq!(changed(&before[0], &after[0]), 0);
    assert!(changed(&before[1], &after[1]) > 10);
    no_message(&window);
}

/// The left button goes down or up.
///
/// # Arguments
///
/// * `pos` - Where the mouse is.
/// * `pressed` - Whether the button goes down, rather than up.
fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Everything that the mouse does during a single frame, as when the computer is busy. The left
/// button goes down at the first place of each stroke, and up at the last one.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `strokes` - The places of the mouse, for each stroke.
pub fn draw_in_a_frame(window: &mut Window, strokes: &[&[Pos2]]) {
    let events = &mut window.input_mut().events;
    for stroke in strokes {
        events.push(Event::PointerMoved(stroke[0]));
        events.push(button(stroke[0], true));
        events.extend(stroke.iter().map(|place| Event::PointerMoved(*place)));
        events.push(button(stroke[stroke.len() - 1], false));
    }
    window.run_steps(4);
}

/// How many pixels a stroke changes, on a new texture.
///
/// # Arguments
///
/// * `strokes` - The places of the mouse, for each stroke.
fn painted_by(strokes: &[&[Vec2]]) -> usize {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let before = pixels(&window, object);
    let center = below_tab(&window, "Scène") + vec2(80.0, 0.0);
    let strokes: Vec<Vec<_>> = strokes
        .iter()
        .map(|stroke| stroke.iter().map(|place| center + *place).collect())
        .collect();
    let strokes: Vec<_> = strokes.iter().map(Vec::as_slice).collect();
    draw_in_a_frame(&mut window, &strokes);
    no_message(&window);
    changed(&before, &pixels(&window, object))
}

/// The mouse goes up then down. Two strokes are not joined.
#[test]
fn every_place_of_the_mouse_is_painted_even_in_a_slow_frame() {
    let [left, top, right] = [vec2(-60.0, 40.0), vec2(0.0, -40.0), vec2(60.0, 40.0)];
    let dot = painted_by(&[&[left]]);
    assert!(dot > 0);
    let curve = painted_by(&[&[left, top, right]]);
    let side = painted_by(&[&[left, top]]);
    let line = painted_by(&[&[left, right]]);
    assert!(
        side > dot && curve > side && curve > line,
        "{dot} {side} {line} {curve}"
    );
    let ends = painted_by(&[&[left], &[right]]);
    assert!(ends > dot && ends < line, "{dot} {ends} {line}");
}

/// A click there would select this other object, which must not stop a stroke.
#[test]
fn a_stroke_can_start_on_another_object() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let center = below_tab(&window, "Scène");
    let places = [vec2(80.0, 0.0), vec2(-110.0, 260.0)].map(|place| center + place);
    let is_other = |window: &mut Window, place: Pos2| {
        window.hover_at(place);
        window.run_steps(2);
        let hovered = window.state_mut().selection().hovered();
        hovered.is_some_and(|it| it != object)
    };
    let is_first = is_other(&mut window, places[0]);
    let [start, end] = if is_first {
        places
    } else {
        [places[1], places[0]]
    };
    assert!(is_other(&mut window, start));
    let before = pixels(&window, object);
    drag(&mut window, start, end);
    assert!(changed(&before, &pixels(&window, object)) > 10);
    assert_eq!(window.state_mut().selection().main(), Some(object));
    no_message(&window);
}

/// Where another object than the painted one is, and where the painted one is.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `object` - The object that is painted.
fn other_and_own(window: &mut Window, object: Entity) -> [Pos2; 2] {
    let center = below_tab(window, "Scène");
    let mut places = [vec2(80.0, 0.0), vec2(-110.0, 260.0)].map(|place| center + place);
    window.hover_at(places[0]);
    window.run_steps(2);
    if window.state_mut().selection().hovered() == Some(object) {
        places.reverse();
    }
    places
}

/// The stroke ends and the click comes in the same frame.
#[test]
fn a_click_right_after_a_stroke_still_selects() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let [other, own] = other_and_own(&mut window, object);
    draw_in_a_frame(&mut window, &[&[own], &[other]]);
    assert_ne!(window.state_mut().selection().main(), Some(object));

    window.state_mut().selection().select(object);
    window.run_steps(2);
    let before = pixels(&window, object);
    window.hover_at(own);
    window.drag_at(own);
    window.run_steps(2);
    let events = &mut window.input_mut().events;
    events.push(button(own, false));
    events.push(Event::PointerMoved(other));
    events.push(button(other, true));
    window.run_steps(3);
    let after = pixels(&window, object);
    assert!(changed(&before, &after) > 0);
    window.input_mut().events.push(button(other, false));
    window.run_steps(3);
    assert_ne!(window.state_mut().selection().main(), Some(object));
    assert_eq!(pixels(&window, object), after);
}

/// The image is so large that it goes under the buttons of its panel.
#[test]
fn nothing_is_painted_under_a_button() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let center = below_tab(&window, "Image");
    window.hover_at(center);
    window.run_steps(1);
    window.input_mut().events.push(Event::Zoom(4.0));
    window.run_steps(3);
    let toggle = window.get_by_role_and_label(Role::Button, "Carte UV");
    let on_button = toggle.rect().center();
    let before = pixels(&window, object);

    draw_in_a_frame(&mut window, &[&[on_button]]);
    draw_in_a_frame(&mut window, &[&[on_button, center]]);
    assert_eq!(pixels(&window, object), before);

    draw_in_a_frame(&mut window, &[&[center]]);
    let dot = pixels(&window, object);
    assert!(changed(&before, &dot) > 0);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(pixels(&window, object), before);

    for strokes in [[center, on_button], [on_button, center]] {
        draw_in_a_frame(&mut window, &strokes.each_ref().map(std::slice::from_ref));
        assert_eq!(pixels(&window, object), dot);
        press(&mut window, Modifiers::COMMAND, Key::Z);
        assert_eq!(pixels(&window, object), before);
    }
}

#[test]
fn two_strokes_of_a_frame_are_undone_one_after_the_other() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let center = below_tab(&window, "Image");
    let before = pixels(&window, object);
    draw_in_a_frame(&mut window, &[&[center]]);
    let first = pixels(&window, object);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    draw_in_a_frame(&mut window, &[&[center], &[center + vec2(90.0, 0.0)]]);
    assert!(changed(&first, &pixels(&window, object)) > 0);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(pixels(&window, object), first);
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(pixels(&window, object), before);
}

#[test]
fn a_stroke_right_after_a_click_elsewhere_is_painted() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let [other, own] = other_and_own(&mut window, object);
    let before = pixels(&window, object);
    window.hover_at(other);
    window.drag_at(other);
    window.run_steps(2);
    window.input_mut().events.push(button(other, false));
    draw_in_a_frame(&mut window, &[&[own, own + vec2(20.0, 0.0)]]);
    assert!(changed(&before, &pixels(&window, object)) > 0);
}

/// Each one is undone by itself.
#[test]
fn each_click_of_a_frame_fills() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    click(&mut window, "Remplir");
    let center = below_tab(&window, "Image");
    let before = pixels(&window, object);
    window.hover_at(center);
    window.run_steps(2);
    draw_in_a_frame(&mut window, &[&[center], &[center]]);
    let undo = |window: &mut Window| press(window, Modifiers::COMMAND, Key::Z);
    undo(&mut window);
    let once = pixels(&window, object);
    undo(&mut window);
    assert_ne!(once, before);
    assert_eq!(pixels(&window, object), before);
}

/// The key is read before the brush, which then ends the stroke.
#[test]
fn undoing_in_the_frame_where_a_stroke_ends_takes_back_this_stroke() {
    let copy = Copy::new();
    let (mut window, object) = open_texture(&copy);
    let center = below_tab(&window, "Scène") + vec2(80.0, 0.0);
    drag(&mut window, center, center + vec2(40.0, 10.0));
    let first = pixels(&window, object);
    window.hover_at(center - vec2(0.0, 40.0));
    window.run_steps(1);
    window.drag_at(center - vec2(0.0, 40.0));
    window.run_steps(1);
    window.hover_at(center - vec2(40.0, 40.0));
    window.run_steps(2);
    assert!(changed(&first, &pixels(&window, object)) > 10);
    let keys = Modifiers::COMMAND;
    let events = &mut window.input_mut().events;
    events.push(button(center - vec2(40.0, 40.0), false));
    events.push(Event::ModifiersChanged(keys));
    events.push(Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: keys,
    });
    window.run_steps(3);
    assert_eq!(changed(&first, &pixels(&window, object)), 0);
}
