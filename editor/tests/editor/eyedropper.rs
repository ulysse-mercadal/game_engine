//! The color of a pixel of the window, when the picture of the window is late or missing.

use crate::window::*;
use editor_api::egui::accesskit::Role;
use editor_api::egui::{Context, FullOutput, Pos2, TexturesDelta, pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, TestRenderer};
use image::{Rgba, RgbaImage};

/// Over the view, where an object would be selected.
const PLACE: Pos2 = pos2(690.0, 300.0);

/// A graphics card that misses its first pictures, then only draws green.
struct Unsteady {
    missed: u32,
}

impl TestRenderer for Unsteady {
    fn handle_delta(&mut self, delta: &mut TexturesDelta) {
        delta.clear();
    }

    fn render(&mut self, _: &Context, _: &FullOutput) -> Result<RgbaImage, String> {
        if self.missed > 0 {
            self.missed -= 1;
            return Err("it is busy".to_owned());
        }
        let size = [SIZE.x as u32, SIZE.y as u32];
        Ok(RgbaImage::from_pixel(
            size[0],
            size[1],
            Rgba([0, 255, 0, 255]),
        ))
    }
}

/// Clicks on the eyedropper of the color of the lamp, then in the view as soon as possible.
///
/// # Arguments
///
/// * `missed` - How many pictures of the window cannot be taken.
fn click_at_once(missed: u32) -> Window {
    let mut window = Harness::builder()
        .with_size(SIZE)
        .renderer(Unsteady { missed })
        .build_ui_state(
            |ui, editor: &mut editor::Editor| editor.ui(ui),
            editor(&project()),
        );
    show_models(&mut window);
    click(&mut window, "Lamp");
    let field = window.get_by_role_and_label(Role::TextInput, "Couleur");
    let field = field.rect().center();
    window.hover_at(field);
    window.run_steps(2);
    let button = window.get_by_role_and_label(Role::Button, "Prélever la couleur : Couleur");
    button.click();
    window.run_steps(1);
    click_at(&mut window, PLACE);
    window.run_steps(6);
    window
}

#[test]
fn a_click_waits_for_the_picture_of_the_window() {
    for missed in [0, 1, 2] {
        let mut window = click_at_once(missed);
        let lamp = find(window.state().world(), "Lamp");
        let color = light_of(&window, lamp).color;
        assert_eq!(color.to_array(), [0.0, 1.0, 0.0], "{missed} missed");
        assert!(window.state_mut().selection().contains(lamp));
        no_message(&window);
    }
}

#[test]
fn a_click_selects_nothing_when_the_window_cannot_be_read() {
    let mut window = click_at_once(u32::MAX);
    let lamp = find(window.state().world(), "Lamp");
    let before = light_of(&window, lamp).color;
    window.hover_at(PLACE + editor_api::egui::vec2(20.0, 0.0));
    window.run_steps(4);
    let text = "La fenêtre n'a pas pu être lue";
    assert!(window.query_all_by_label(text).next().is_some());
    click_at(&mut window, PLACE);
    assert!(window.query_all_by_label(text).next().is_none());
    assert_eq!(light_of(&window, lamp).color, before);
    assert!(window.state_mut().selection().contains(lamp));
}
