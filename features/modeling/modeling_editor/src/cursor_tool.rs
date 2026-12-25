//! The mouse that places the cursor, and how it is drawn.

use crate::cursor::{CursorPlace, PlaceCursor};
use crate::state::Modeling;
use editor_api::egui::{Color32, Modifiers, PointerButton, Response, Stroke, Ui, Vec2, vec2};
use glam::Vec3;
use modeling_editor_types::Cursor;
use scene_editor_types::ToolContext;

/// Whether the user presses a button of the mouse to place the cursor.
///
/// # Arguments
///
/// * `button` - The button.
/// * `modifiers` - The keys that are held.
/// * `state` - What the user is doing.
pub fn is_for_cursor(button: PointerButton, modifiers: Modifiers, state: &Modeling) -> bool {
    match button {
        PointerButton::Secondary => modifiers.shift && !modifiers.command && !modifiers.alt,
        PointerButton::Primary => state.places_cursor && !modifiers.alt,
        _ => false,
    }
}

/// The button of the mouse that is for the cursor: it was pressed in the view for that, and was not
/// released before this frame.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `view` - What the mouse does in it.
/// * `state` - What the user is doing.
fn cursor_button(ui: &Ui, view: &Response, state: &Modeling) -> Option<PointerButton> {
    let is_held = |button: &PointerButton| {
        ui.input(|input| {
            input.pointer.button_down(*button) || input.pointer.button_released(*button)
        })
    };
    let is_new = |button: &PointerButton| {
        let is_on_view = view.is_pointer_button_down_on() || view.clicked_by(*button);
        is_on_view
            && ui.input(|input| {
                let is_pressed = input.pointer.button_pressed(*button);
                is_pressed && is_for_cursor(*button, input.modifiers, state)
            })
    };
    let buttons = [PointerButton::Primary, PointerButton::Secondary];
    let new = || buttons.into_iter().find(is_new);
    state.cursor_button.filter(is_held).or_else(new)
}

/// Puts the cursor under the mouse, on what is there or else as far as it was. It follows the mouse
/// until the button is released, whatever the keys become.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read and change.
/// * `state` - What the user is doing.
pub fn follow_mouse(ui: &Ui, ctx: &mut ToolContext, state: &mut Modeling) {
    state.cursor_button = cursor_button(ui, ctx.view, state);
    let pointer = ui.input(|input| input.pointer.latest_pos());
    let Some(pointer) = pointer.filter(|_| state.cursor_button.is_some()) else {
        return;
    };
    let known = ctx.session.get_or_default::<Cursor>().0;
    let point = (ctx.surface)(pointer).or_else(|| {
        let ray = ctx.projection.ray(pointer);
        let view = [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| ctx.projection.direction(axis).z);
        let view = Vec3::from(view);
        let far = (known - ray.origin).dot(view) / ray.direction.dot(view);
        let point = ray.origin + ray.direction * far;
        (far > ray.start && point.is_finite()).then_some(point)
    });
    if let Some(point) = point.filter(|point| *point != known) {
        ctx.commands.act(&PlaceCursor {
            to: CursorPlace::Point,
            point,
        });
    }
}

/// Draws the cursor over the image.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read.
pub fn draw(ui: &Ui, ctx: &mut ToolContext) {
    const RADIUS: f32 = 8.0;
    let place = ctx.session.get_or_default::<Cursor>().0;
    let Some(center) = ctx.projection.point(place) else {
        return;
    };
    let painter = ui.painter_at(ctx.view.rect);
    let strokes = [
        Stroke::new(3.5, Color32::from_black_alpha(140)),
        Stroke::new(1.5, Color32::WHITE),
    ];
    for stroke in strokes {
        painter.circle_stroke(center, RADIUS, stroke);
        for side in [
            vec2(1.0, 0.0),
            vec2(-1.0, 0.0),
            vec2(0.0, 1.0),
            vec2(0.0, -1.0),
        ] {
            let ends = [side * (RADIUS - 3.0), side * (RADIUS + 5.0)];
            painter.line_segment(ends.map(|end: Vec2| center + end), stroke);
        }
    }
}
