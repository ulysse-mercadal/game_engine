//! Materials and their images, changed in the panel "Matériau".

use crate::scenes::Copy;
use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use engine_api::Assets;
use engine_api::ecs::Entity;
use glam::Vec3;
use scene_types::{Image, Material, MeshInstance};

/// Selects an object of the model that comes with the project.
///
/// # Arguments
///
/// * `window` - The editor.
pub fn select_crate(window: &mut Window) -> Entity {
    let object = {
        let objects = window.state().world().query::<(Entity, &MeshInstance)>();
        objects.iter().next().expect("the model has objects").0
    };
    window.state_mut().selection().select(object);
    window.run_steps(3);
    open_tab(window, "Matériau");
    object
}

/// The name of the material of an object, and what it is.
///
/// # Arguments
///
/// * `window` - The editor.
/// * `object` - The object to look at.
pub fn material_of(window: &Window, object: Entity) -> (String, Material) {
    let world = window.state().world();
    let path = world.get::<MeshInstance>(object).unwrap().material.clone();
    let assets = world.resource::<Assets>().unwrap();
    let material = assets.get::<Material>(&path).unwrap().clone();
    (path, material)
}

#[test]
fn a_material_of_a_model_is_copied_then_changed_and_saved() {
    let copy = Copy::new();
    let mut window = copy.open();
    let object = select_crate(&mut window);
    let (old, _) = material_of(&window, object);
    assert!(old.starts_with("models/"), "{old}");
    click(&mut window, "Rendre modifiable");
    let (path, _) = material_of(&window, object);
    assert!(path.starts_with("materials/"), "{path}");

    write_number(&mut window, "Rugosité", "0.25");
    choose_in(&mut window, "Couleur", "Nouvelle image, 1024 pixels");
    let (_, material) = material_of(&window, object);
    assert_eq!(material.roughness, 0.25);
    let image = material.images.color.expect("it was added");
    let kept = |window: &Window| material_of(window, object).1.images.color;
    choose_in(&mut window, "Couleur", "Retirer l’image");
    assert_eq!(kept(&window), None);
    undo(&mut window);
    assert_eq!(kept(&window).as_ref(), Some(&image));
    assert!(!copy.0.path().join(&path).exists(), "it is not saved yet");
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert!(copy.0.path().join(&image).exists());
    no_message(&window);

    let mut again = copy.open();
    let object = select_crate(&mut again);
    let (found, material) = material_of(&again, object);
    assert_eq!((found, material.roughness), (path, 0.25));
    let assets = again.state().world().resource::<Assets>().unwrap();
    assert_eq!(assets.get::<Image>(&image).unwrap().size(), [1024, 1024]);
}

#[test]
fn what_is_not_saved_is_given_up_with_the_scene() {
    let copy = Copy::new();
    let mut window = copy.open();
    let object = select_crate(&mut window);
    click(&mut window, "Rendre modifiable");
    let (path, _) = material_of(&window, object);
    press(&mut window, Modifiers::COMMAND, Key::N);
    click(&mut window, "Ne pas enregistrer");
    let assets = window.state().world().resource::<Assets>().unwrap();
    assert!(assets.get::<Material>(&path).is_none());
    assert!(!copy.0.path().join(&path).exists());
}

/// Roughness and metallic share an image.
#[test]
fn what_is_rarely_used_is_in_closed_blocks() {
    let mut window = open();
    let object = select_crate(&mut window);
    choose_in(&mut window, "Matériau", "Nouveau matériau");
    let is_shown = |window: &Window| {
        let field = window.query_by_role_and_label(Role::SpinButton, "Éclat");
        field.is_some()
    };
    assert!(!is_shown(&window));
    click(&mut window, "Émission");
    assert!(is_shown(&window));
    write_number(&mut window, "Éclat", "3");
    assert_eq!(material_of(&window, object).1.emission, Vec3::splat(3.0));
    choose_in(&mut window, "Métallique", "Nouvelle image, 1024 pixels");
    let (_, material) = material_of(&window, object);
    assert!(material.images.roughness_metallic.is_some());
    no_message(&window);
}

#[test]
fn closed_blocks_can_be_read_while_the_game_runs() {
    let mut window = open();
    select_crate(&mut window);
    choose_in(&mut window, "Matériau", "Nouveau matériau");
    click(&mut window, "Lancer");
    click(&mut window, "Émission");
    let field = window.get_by_role_and_label(Role::SpinButton, "Éclat");
    assert!(field.accesskit_node().is_disabled());
    click(&mut window, "Émission");
    let field = window.query_by_role_and_label(Role::SpinButton, "Éclat");
    assert!(field.is_none());
    no_message(&window);
}

#[test]
fn an_object_can_get_a_new_material_and_lose_it() {
    let mut window = open();
    let object = select_crate(&mut window);
    let (old, _) = material_of(&window, object);
    choose_in(&mut window, "Matériau", "Nouveau matériau");
    let (path, material) = material_of(&window, object);
    assert_eq!(path, "materials/Material.material");
    assert_eq!(material, Material::default());
    undo(&mut window);
    assert_eq!(material_of(&window, object).0, old);
    no_message(&window);
}

/// A model can have a relief below 0.
#[test]
fn a_value_out_of_the_limits_does_not_block_the_others() {
    let mut window = Copy::new().open();
    let object = select_crate(&mut window);
    click(&mut window, "Rendre modifiable");
    let (path, mut material) = material_of(&window, object);
    material.relief = -1.0;
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(&path, material);
    drop(assets);
    window.run_steps(2);
    write_number(&mut window, "Rugosité", "0.25");
    let (_, material) = material_of(&window, object);
    assert_eq!((material.roughness, material.relief), (0.25, -1.0));
    no_message(&window);
}

/// The square of the picker has black along its bottom.
#[test]
fn a_glow_stays_as_strong_when_its_color_goes_through_black() {
    let mut window = Copy::new().open();
    let object = select_crate(&mut window);
    click(&mut window, "Rendre modifiable");
    let (path, mut material) = material_of(&window, object);
    material.emission = Vec3::X * 8.0;
    let world = window.state_mut().world_mut();
    let mut assets = world.resource_mut::<Assets>().unwrap();
    assets.insert(&path, material);
    drop(assets);
    window.run_steps(2);
    click(&mut window, "Émission");
    let dots = window.get_all_by_role_and_label(Role::ColorWell, "Choisir la couleur : Couleur");
    let dot = dots.last().expect("the emission has a color").rect();
    click_at(&mut window, dot.center());
    let square = window.get_by_label("Saturation et luminosité").rect();
    let strength =
        |window: &Window| (material_of(window, object).1.emission.max_element() * 100.0).round();
    window.drag_at(square.center());
    window.run_steps(2);
    assert_eq!(strength(&window), 800.0);
    window.hover_at(square.center_bottom());
    window.run_steps(2);
    assert_eq!(strength(&window), 0.0);
    window.hover_at(square.center());
    window.run_steps(2);
    window.drop_at(square.center());
    window.run_steps(2);
    assert_eq!(strength(&window), 800.0);
    no_message(&window);
}
