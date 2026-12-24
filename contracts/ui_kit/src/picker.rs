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
pub fn picker(ui: &mut Ui, value: [u8; 3]) -> Option<[u8; 3]> {
    let id = ui.scope_id().with("chosen");
    // A gray has no hue, so the last one that was chosen is kept.
    let chosen = ui.data(|data| data.get_temp::<HsvaGamma>(id));
    let mut color = chosen
        .filter(|color| to_rgb(*color) == value)
        .unwrap_or_else(|| Hsva::from_srgb(value).into());
    ui.spacing_mut().item_spacing.y = 8.0;
    square(ui, &mut color);
    bar(ui, &mut color);
    ui.data_mut(|data| data.insert_temp(id, color));
    let new = to_rgb(color);
    (new != value).then_some(new)
}

fn square(ui: &mut Ui, color: &mut HsvaGamma) {
    let (area, response) = surface(ui, vec2(SQUARE, SQUARE), tr("Saturation and brightness"));
    if let Some(position) = held(area, &response) {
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
}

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

fn surface(ui: &mut Ui, space: Vec2, name: &str) -> (Rect, Response) {
    let (area, response) = ui.allocate_exact_size(space, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(Role::Slider, true, name));
    (area, response)
}

/// Where the pointer holds an area, from 0 to 1.
fn held(area: Rect, response: &Response) -> Option<Vec2> {
    let pointer = response.interact_pointer_pos()?;
    Some(vec2(
        remap_clamp(pointer.x, area.x_range(), 0.0..=1.0),
        remap_clamp(pointer.y, area.y_range(), 0.0..=1.0),
    ))
}

fn at(area: Rect, position: Vec2) -> Pos2 {
    pos2(
        lerp(area.x_range(), position.x),
        lerp(area.y_range(), position.y),
    )
}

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

fn handle(ui: &Ui, center: Pos2, color: HsvaGamma) {
    let area = Rect::from_center_size(center, Vec2::splat(BAR));
    let line = (2.0, Color32::WHITE);
    let painter = ui.painter();
    painter.rect(area, BAR / 2.0, color, line, StrokeKind::Inside);
    painter.circle_stroke(center, BAR / 2.0, (1.0, Theme::of(ui).outline));
}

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
