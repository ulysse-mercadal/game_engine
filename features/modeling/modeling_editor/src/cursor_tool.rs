//! The mouse that places the cursor, and how it is drawn.

use crate::cursor::{CursorPlace, PlaceCursor};
use crate::own_tool::OwnTool;
use crate::state::Modeling;
use editor_api::egui::{
    Color32, Modifiers, Painter, PointerButton, Pos2, Response, Shape, Stroke, Ui, Vec2, vec2,
};
use editor_api::ui_kit::{is_pressed_on, view};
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
        PointerButton::Primary => (state.own_tool == OwnTool::Cursor) && !modifiers.alt,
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
        let pressed = ui.input(|input| {
            let is_pressed = input.pointer.button_pressed(*button);
            let is_meant = is_pressed && is_for_cursor(*button, input.modifiers, state);
            input.pointer.interact_pos().filter(|_| is_meant)
        });
        pressed.is_some_and(|place| is_pressed_on(ui, view, place))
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
    let known = ctx.session.get_or_default::<Cursor>().place;
    let on_surface = (ctx.surface)(pointer);
    let point = on_surface.or_else(|| ctx.projection.level_with(pointer, known));
    if let Some(point) = point.filter(|point| *point != known) {
        ctx.commands.act(&PlaceCursor {
            to: CursorPlace::Point,
            point,
            normal: on_surface.map_or(Vec3::ZERO, |point| normal_at(ctx, pointer, point)),
        });
    }
}

/// Where the surface under the mouse looks, from the places around it. It has no length if nothing is around.
///
/// # Arguments
///
/// * `ctx` - What the tool can read.
/// * `pointer` - The place on the screen.
/// * `point` - The surface there.
fn normal_at(ctx: &ToolContext, pointer: Pos2, point: Vec3) -> Vec3 {
    const NEAR: f32 = 1.5;
    let along = |step: Vec2| {
        let sides = [step, -step].into_iter();
        let ways = sides.filter_map(|side| {
            let way = (ctx.surface)(pointer + side)? - point;
            Some(if side == step { way } else { -way })
        });
        ways.min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
    };
    let right = along(vec2(NEAR, 0.0));
    let down = along(vec2(0.0, NEAR));
    let normal = right.zip(down).map(|(right, down)| down.cross(right));
    normal.map_or(Vec3::ZERO, Vec3::normalize_or_zero)
}

/// Draws the cursor over the image.
///
/// # Arguments
///
/// * `ui` - The view.
/// * `ctx` - What the tool can read.
pub fn draw(ui: &Ui, ctx: &mut ToolContext) {
    let place = ctx.session.get_or_default::<Cursor>().place;
    if let Some(center) = ctx.projection.point(place) {
        mark(&ui.painter_at(ctx.view.rect), center);
    }
}

/// Draws the mark of the cursor: a diamond with another one in it.
///
/// # Arguments
///
/// * `painter` - Where to draw.
/// * `center` - The middle of the mark.
pub fn mark(painter: &Painter, center: Pos2) {
    const RADIUS: f32 = 9.0;
    const INSIDE: f32 = 3.0;
    let corners = |radius: f32| {
        let sides = [
            vec2(0.0, -1.0),
            vec2(1.0, 0.0),
            vec2(0.0, 1.0),
            vec2(-1.0, 0.0),
        ];
        sides.map(|side| center + side * radius).to_vec()
    };
    for stroke in [
        Stroke::new(5.0, Color32::from_black_alpha(190)),
        Stroke::new(2.0, Color32::WHITE),
    ] {
        painter.add(Shape::closed_line(corners(RADIUS), stroke));
    }
    painter.add(Shape::convex_polygon(
        corners(INSIDE),
        view::SELECTION,
        Stroke::NONE,
    ));
}
