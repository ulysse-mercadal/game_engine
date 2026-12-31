use crate::{Theme, tr};
use egui::epaint::{Hsva, HsvaGamma, Mesh, Vertex, WHITE_UV};
use egui::{
    Color32, Pos2, Rect, Response, Role, Sense, Shape, StrokeKind, Ui, Vec2, WidgetInfo, lerp,
    pos2, remap_clamp, vec2,
};

const SQUARE: f32 = 200.0;
const BAR: f32 = 14.0;
/// Colors are exact at the corners of the cells, and blended between them.
const CELLS: u32 = 24;

/// A square for how strong and bright a color is, over a bar for its hue. Returns the
/// new color when it changes.
///
/// A gray has no hue, so the last one that was chosen is kept.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `value` - The color now. `None` if several things differ: it starts from white, and any
///   point of the square is then a new color.
pub fn picker(ui: &mut Ui, value: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let start = value.unwrap_or([255; 3]);
    let id = ui.scope_id().with("chosen");
    let chosen = ui.data(|data| data.get_temp::<HsvaGamma>(id));
    let mut color = chosen
        .filter(|color| to_rgb(*color) == start)
        .unwrap_or_else(|| Hsva::from_srgb(start).into());
    ui.spacing_mut().item_spacing.y = 8.0;
    let is_held = square(ui, &mut color);
    bar(ui, &mut color);
    ui.data_mut(|data| data.insert_temp(id, color));
    let new = to_rgb(color);
    let is_first = value.is_none() && is_held;
    (is_first || new != start).then_some(new)
}

/// Draws the square, and changes how strong and bright the color is. Returns whether the
/// user holds it.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `color` - The color to change.
fn square(ui: &mut Ui, color: &mut HsvaGamma) -> bool {
    let (area, response) = surface(ui, vec2(SQUARE, SQUARE), tr("Saturation and brightness"));
    let held = held(area, &response);
    if let Some(position) = held {
        color.s = position.x;
        color.v = 1.0 - position.y;
    }
    let shade = |position: Vec2| HsvaGamma {
        s: position.x,
        v: 1.0 - position.y,
        ..*color
    };
    ui.painter().add(gradient(area, [CELLS, CELLS], shade));
    let position = vec2(color.s, 1.0 - color.v);
    handle(ui, at(area, position), *color);
    held.is_some()
}

/// Draws the bar, and changes the hue of the color.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `color` - The color to change.
fn bar(ui: &mut Ui, color: &mut HsvaGamma) {
    let (area, response) = surface(ui, vec2(SQUARE, BAR), tr("Hue"));
    if let Some(position) = held(area, &response) {
        color.h = position.x;
    }
    let pure = |h| HsvaGamma {
        h,
        s: 1.0,
        v: 1.0,
        a: 1.0,
    };
    let shade = |position: Vec2| pure(position.x);
    ui.painter().add(gradient(area, [CELLS * 2, 1], shade));
    handle(ui, at(area, vec2(color.h, 0.5)), pure(color.h));
}

/// Takes the room for something where a point can be held.
///
/// # Arguments
///
/// * `ui` - Where to take it.
/// * `space` - The size.
/// * `name` - What it changes, for screen readers.
fn surface(ui: &mut Ui, space: Vec2, name: &str) -> (Rect, Response) {
    let (area, response) = ui.allocate_exact_size(space, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, true, name));
    (area, response)
}

/// Where the pointer holds an area, from 0 to 1.
///
/// # Arguments
///
/// * `area` - The square or the bar.
/// * `response` - What the user does with it.
fn held(area: Rect, response: &Response) -> Option<Vec2> {
    let pointer = response.interact_pointer_pos()?;
    Some(vec2(
        remap_clamp(pointer.x, area.x_range(), 0.0..=1.0),
        remap_clamp(pointer.y, area.y_range(), 0.0..=1.0),
    ))
}

/// The point of an area at a position from 0 to 1.
///
/// # Arguments
///
/// * `area` - The square or the bar.
/// * `position` - The position from the left and from the top.
fn at(area: Rect, position: Vec2) -> Pos2 {
    pos2(
        lerp(area.x_range(), position.x),
        lerp(area.y_range(), position.y),
    )
}

/// A shape where the color changes smoothly.
///
/// # Arguments
///
/// * `area` - Where it is.
/// * `cells` - How many columns and rows it is made of.
/// * `shade` - The color at each position, from 0 to 1.
fn gradient(area: Rect, cells: [u32; 2], shade: impl Fn(Vec2) -> HsvaGamma) -> Shape {
    let [columns, rows] = cells;
    let mut mesh = Mesh::default();
    for row in 0..=rows {
        for column in 0..=columns {
            let position = vec2(column as f32 / columns as f32, row as f32 / rows as f32);
            mesh.vertices.push(Vertex {
                pos: at(area, position),
                uv: WHITE_UV,
                color: shade(position).into(),
            });
        }
    }
    let width = columns + 1;
    for row in 0..rows {
        for column in 0..columns {
            let corner = row * width + column;
            mesh.add_triangle(corner, corner + 1, corner + width);
            mesh.add_triangle(corner + 1, corner + width, corner + width + 1);
        }
    }
    mesh.into()
}

/// Draws the circle that shows the chosen point.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `center` - The point.
/// * `color` - The color.
fn handle(ui: &Ui, center: Pos2, color: HsvaGamma) {
    let area = Rect::from_center_size(center, Vec2::splat(BAR));
    let line = (2.0, Color32::WHITE);
    let painter = ui.painter();
    painter.rect(area, BAR / 2.0, color, line, StrokeKind::Inside);
    painter.circle_stroke(center, BAR / 2.0, (1.0, Theme::of(ui).outline));
}

/// The color as the screen shows it.
///
/// # Arguments
///
/// * `color` - The color.
fn to_rgb(color: HsvaGamma) -> [u8; 3] {
    Hsva::from(color).to_srgb()
}

#[cfg(test)]
mod tests {
    use super::to_rgb;
    use egui::epaint::Hsva;

    #[test]
    fn a_color_that_is_not_touched_does_not_change() {
        for value in [[170, 203, 255], [0, 0, 0], [255, 197, 134], [1, 2, 3]] {
            assert_eq!(to_rgb(Hsva::from_srgb(value).into()), value);
        }
    }
}
